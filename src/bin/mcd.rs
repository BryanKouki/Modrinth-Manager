//! Command-line edition.

use modrinth_collection_downloader::{self as core, Client, Event, Lang, Options, SaveMode};
use std::io::{self, BufRead, Write};
use std::sync::atomic::AtomicBool;

const HELP: &str = "mcd - download a public Modrinth collection

  -c, --collection <id|url>   collection
  -v, --mc-version <ver>      Minecraft version, e.g. 1.21.1
  -l, --loader <name>         fabric, forge, neoforge, quilt, paper, ...
  -d, --dest <folder>         destination (default: current folder)
      --zip | --mrpack        save as .zip or .mrpack instead of a folder
      --no-mods --no-resourcepacks --no-shaders --no-deps
      --allow-beta            do not prefer stable releases
      --exclude <a,b>         project IDs or slugs to leave out
      --select                choose items to exclude interactively
      --list-items            list the items and exit
      --workers <n>           parallel downloads (default: 8)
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
    if let Err(e) = cli().await {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

async fn cli() -> Result<(), String> {
    let mut o = Options { destination: ".".into(), ..Default::default() };
    let (mut list, mut select, mut yes) = (false, false, false);
    let mut exclude: Vec<String> = Vec::new();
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
            "-y" | "--yes" => yes = true,
            "--version" => return Ok(println!("{}", env!("CARGO_PKG_VERSION"))),
            "-h" | "--help" => return Ok(println!("{HELP}")),
            _ => return Err(format!("unknown option {arg} (see --help)")),
        }
    }
    let l = o.lang;
    if o.collection.is_empty() {
        o.collection = ask(l.t("Collection ID or URL", "ID ou URL da coleção"));
    }

    if list || select || !exclude.is_empty() {
        let items = Client::new().items(&o.collection, l).await?;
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
    if !yes && !matches!(ask(l.t("Download? [y/N]", "Baixar? [s/N]")).to_lowercase().as_str(), "y" | "s") {
        return Ok(());
    }

    let report = core::run(o, &AtomicBool::new(false), &|event| {
        if let Event::Log { message, .. } = event {
            println!("{message}");
        }
    })
    .await?;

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
