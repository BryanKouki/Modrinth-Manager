//! Command-line edition.

use modrinth_manager::collection::{self, Options, SaveMode};
use modrinth_manager::{doctor, modrinth_id, pack, Event, Lang};
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::sync::atomic::AtomicBool;

const HELP: &str = "mrm - Modrinth Manager on the command line

  -c, --collection <id|url>   download a collection
  -v, --mc-version <ver>      Minecraft version, e.g. 1.21.1
  -l, --loader <name>         fabric, forge, neoforge, quilt, paper, ...
  -d, --dest <folder>         destination (default: current folder)
      --zip | --mrpack        save as .zip or .mrpack instead of a folder
      --no-mods --no-resourcepacks --no-shaders --no-deps
      --allow-beta            do not prefer stable releases
      --exclude <a,b>         project IDs or slugs to leave out
      --select                choose items to exclude interactively
      --list-items            list the items and exit
      --check                 only check which items have a version for -v / -l
      --workers <n>           parallel downloads (default: 8)

      --doctor <folder>       crash check: find mod problems in a game folder and explain the last crash
      --pack <slug|url|file>  install a modpack (newest version, or the newest for -v) into a new folder in -d

      --lang <en|pt>
  -y, --yes                   no confirmation
      --version  -h, --help";

fn ask(question: &str) -> String {
    print!("{question}: ");
    let _ = io::stdout().flush();
    let mut line = String::new();
    let _ = io::stdin().lock().read_line(&mut line);
    line.trim().to_string()
}

#[tokio::main]
async fn main() {
    // Started without arguments (e.g. double-clicked): keep the console open at the end.
    let interactive = std::env::args().len() == 1;
    let result = cli().await;
    if let Err(e) = &result {
        eprintln!("{e}");
    }
    if interactive {
        ask("\nPress Enter to close");
    }
    std::process::exit(result.is_err() as i32);
}

async fn cli() -> Result<(), String> {
    let mut o = Options { destination: ".".into(), ..Default::default() };
    let (mut list, mut select, mut yes, mut check) = (false, false, false, false);
    let mut exclude: Vec<String> = Vec::new();
    let mut doctor: Option<String> = None;
    let mut modpack: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "-c" | "--collection" => o.collection = value()?,
            "-v" | "--mc-version" => o.mc_version = value()?,
            "-l" | "--loader" => o.loader = value()?,
            "-d" | "--dest" => o.destination = value()?,
            "--exclude" => exclude.extend(value()?.split(',').map(|s| s.trim().to_string())),
            "--workers" => o.workers = value()?.parse().map_err(|_| "--workers needs a number")?,
            "--lang" => o.lang = match value()?.as_str() { "pt" => Lang::Pt, "en" => Lang::En, _ => return Err("--lang: en or pt".into()) },
            "--zip" | "--mrpack" => {
                if o.save_mode != SaveMode::Folder {
                    return Err("use only one of --zip / --mrpack".into());
                }
                o.save_mode = if arg == "--zip" { SaveMode::Zip } else { SaveMode::Mrpack };
            }
            "--no-mods" => o.include_mods = false,
            "--no-resourcepacks" => o.include_resourcepacks = false,
            "--no-shaders" => o.include_shaders = false,
            "--no-deps" => o.dependencies = false,
            "--allow-beta" => o.prefer_stable = false,
            "--list-items" => list = true,
            "--select" => select = true,
            "--check" => check = true,
            "--doctor" => doctor = Some(value()?),
            "--pack" => modpack = Some(value()?),
            "-y" | "--yes" => yes = true,
            "--version" => return Ok(println!("{}", env!("CARGO_PKG_VERSION"))),
            "-h" | "--help" => return Ok(println!("{HELP}")),
            _ => return Err(format!("unknown option {arg} (see --help)")),
        }
    }
    let l = o.lang;
    if let Some(folder) = doctor {
        return crash_check(&folder, l);
    }
    if let Some(source) = modpack {
        return install_pack(&source, &o.mc_version, &o.destination, l).await;
    }
    if o.collection.is_empty() {
        o.collection = ask(l.t("Collection ID or URL", "ID ou URL da coleção"));
    }

    if list || select || !exclude.is_empty() {
        let items = collection::items(&o.collection, l).await?;
        if list || select {
            for (i, item) in items.iter().enumerate() {
                println!("{:>3}. {} [{}] {}", i + 1, item.name, item.kind, item.id);
            }
        }
        if list {
            return Ok(());
        }
        if select {
            let picked = ask(l.t("Numbers to exclude (e.g. 2,5)", "Números para excluir (ex: 2,5)"));
            for n in picked.split(',').filter_map(|n| n.trim().parse::<usize>().ok()) {
                exclude.extend(items.get(n.wrapping_sub(1)).map(|i| i.id.clone()));
            }
        }
        o.excluded = items.iter().filter(|i| exclude.iter().any(|x| *x == i.id || *x == i.slug)).map(|i| i.id.clone()).collect();
    }

    if o.mc_version.is_empty() {
        o.mc_version = ask(l.t("Minecraft version", "Versão do Minecraft"));
    }
    if o.loader.is_empty() {
        o.loader = ask("Loader");
    }
    if o.mc_version.is_empty() || o.loader.is_empty() {
        return Err(l.t("Version and loader are required.", "Versão e loader são obrigatórios.").into());
    }
    if check {
        let target = format!("Minecraft {} / {}", o.mc_version, o.loader);
        let report = collection::check(o).await?;
        let total = report.success.len() + report.incompatible.len() + report.failed.len();
        println!("{target}: {} {} {total} {}", report.success.len(), l.t("of", "de"), l.t("available", "disponíveis"));
        for p in &report.incompatible {
            println!("  - {}", p.name);
        }
        for p in &report.failed {
            println!("  - {}: {}", p.name, p.reason);
        }
        return match report.incompatible.len() + report.failed.len() {
            0 => Ok(()),
            _ => Err(l.t("Not everything is available.", "Nem tudo está disponível.").into()),
        };
    }
    if !yes && !matches!(ask(l.t("Download? [y/N]", "Baixar? [s/N]")).to_lowercase().as_str(), "y" | "s") {
        return Ok(());
    }

    let report = collection::run(o, &AtomicBool::new(false), &print_log).await?;

    println!(
        "\n{}: {}  {}: {}  {}: {}  {}: {}",
        l.t("ok", "ok"), report.success.len(),
        l.t("failed", "falharam"), report.failed.len(),
        l.t("incompatible", "incompatíveis"), report.incompatible.len(),
        l.t("skipped", "ignorados"), report.skipped.len(),
    );
    for p in report.failed.iter().chain(&report.incompatible) {
        println!("  - {}: {}", p.name, p.reason);
    }
    if report.failed.is_empty() { Ok(()) } else { Err(l.t("Some items failed.", "Alguns itens falharam.").into()) }
}

fn print_log(event: Event) {
    if let Event::Log { message, .. } = event {
        println!("{message}");
    }
}

async fn install_pack(source: &str, mc: &str, dest: &str, l: Lang) -> Result<(), String> {
    let version = if Path::new(source).is_file() {
        source.to_string()
    } else {
        let id = modrinth_id(source, "modpack").ok_or(l.t("Not a modpack link, slug or file.", "Não é link, slug nem arquivo de modpack."))?;
        pack::newest_version(&id, mc).await.ok_or(l.t("Modpack not found, or no version for that Minecraft.", "Modpack não encontrado, ou sem versão para esse Minecraft."))?
    };
    let report = pack::install(&version, dest, l, &AtomicBool::new(false), &print_log).await?;
    println!("
{}: {}  {}: {}  {}: {}", l.t("ok", "ok"), report.success.len(), l.t("failed", "falharam"), report.failed.len(), l.t("left out", "de fora"), report.skipped.len());
    for p in &report.failed {
        println!("  - {}: {}", p.name, p.reason);
    }
    if report.failed.is_empty() { Ok(()) } else { Err(l.t("Some files failed.", "Alguns arquivos falharam.").into()) }
}

fn crash_check(folder: &str, l: Lang) -> Result<(), String> {
    let d = doctor::diagnose(Path::new(folder), l)?;
    let minecraft = match (d.minecraft.is_empty(), d.minecraft_guessed) {
        (true, _) => String::new(),
        (false, true) => format!("Minecraft {}?", d.minecraft),
        (false, false) => format!("Minecraft {}", d.minecraft),
    };
    let game = [format!("{} {}", d.loader, d.loader_version).trim().to_string(), minecraft, format!("{} mods", d.mods)];
    println!("{}\n", game.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(", "));

    println!("{}", l.t("Before playing:", "Antes de jogar:"));
    if d.problems.is_empty() {
        println!("  {}", l.t("No problems found in the mods.", "Nenhum problema encontrado nos mods."));
    }
    for f in &d.problems {
        let tag = if f.level == "error" { l.t("error", "erro") } else { l.t("warning", "aviso") };
        println!("  [{tag}] {}", f.text);
    }

    match &d.crash {
        None => println!("\n{}", l.t("No crash found in the logs.", "Nenhum crash encontrado nos logs.")),
        Some(c) => {
            println!("\n{} {}", l.t("Last crash:", "Último crash:"), c.file);
            if c.old {
                println!("  {}", l.t("(from before the last launch)", "(de antes da última vez que o jogo abriu)"));
            }
            println!("  {}", c.summary);
            if !c.suspects.is_empty() {
                let names: Vec<&str> = c.suspects.iter().map(|s| s.name.as_str()).collect();
                println!("  {} {}", l.t("Likely cause:", "Provável causa:"), names.join(", "));
            }
            for line in &c.lines {
                println!("    {line}");
            }
        }
    }
    Ok(())
}
