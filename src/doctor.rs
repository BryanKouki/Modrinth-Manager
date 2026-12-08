//! Crash check: reads a game folder (mods, logs, crash reports) and says in plain
//! words what will stop the game from starting, or why it crashed last time, with
//! the fixes that apply. Reading is local only; fixes run in `game` when asked.

use crate::Lang;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{BufReader, Cursor, Read, Seek};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use zip::ZipArchive;

/// One action that may solve a finding. Files are names inside the mods folder.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum Fix {
    Disable { file: String },
    /// Rename x.jar.disabled back to x.jar.
    Enable { file: String },
    Update { file: String },
    /// Find a mod with this mod ID on Modrinth and install it.
    Install { id: String },
}

#[derive(Serialize)]
pub struct Finding {
    /// "error" stops the game from starting; "warn" may cause trouble.
    pub level: &'static str,
    pub text: String,
    pub fixes: Vec<Fix>,
    /// Every fix should be applied; otherwise the fixes are a choice (pick one).
    pub auto: bool,
}

#[derive(Serialize)]
pub struct Suspect {
    pub name: String,
    /// The jar in the mods folder, when known.
    pub file: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Crash {
    pub file: String,
    /// Milliseconds since the Unix epoch.
    pub modified: u64,
    /// The crash happened before the most recent launch.
    pub old: bool,
    pub summary: String,
    pub suspects: Vec<Suspect>,
    pub lines: Vec<String>,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Diagnosis {
    pub loader: String,
    pub loader_version: String,
    pub minecraft: String,
    /// Guessed from what most mods ask for, because no log says it.
    pub minecraft_guessed: bool,
    pub mods: usize,
    pub problems: Vec<Finding>,
    pub crash: Option<Crash>,
}

fn say(l: Lang, en: String, pt: String) -> String {
    if l == Lang::Pt { pt } else { en }
}

// -- versions -----------------------------------------------------------------

fn qualifier(t: &str) -> Option<u8> {
    match t {
        "snapshot" => Some(0),
        "a" | "alpha" => Some(1),
        "b" | "beta" => Some(2),
        "m" | "milestone" => Some(3),
        "pre" | "rc" | "cr" => Some(4),
        _ => None,
    }
}

/// When one version has more parts: numbers mean newer, a pre-release tag means older,
/// any other word (a loader name, a tag) is ignored.
fn tail(t: &str) -> Ordering {
    match t.parse::<u64>() {
        Ok(0) => Ordering::Equal,
        Ok(_) => Ordering::Greater,
        Err(_) if qualifier(t).is_some() => Ordering::Less,
        Err(_) => Ordering::Equal,
    }
}

/// Loose order that fits both Fabric (semver) and NeoForge/Forge (Maven) versions:
/// numbers compare as numbers, alpha/beta/rc come before the release, `+build` is ignored.
/// Parts after "-" compare after the part before it, as in Maven: 1.21.1-3.9 > 1.21-4.0.
pub fn cmp_version(a: &str, b: &str) -> Ordering {
    fn parts(v: &str) -> Vec<Vec<String>> {
        v.trim().split('+').next().unwrap_or("").split('-').map(tokens).collect()
    }
    let (x, y) = (parts(a), parts(b));
    for i in 0..x.len().max(y.len()) {
        let order = cmp_tokens(x.get(i).map_or(&[], Vec::as_slice), y.get(i).map_or(&[], Vec::as_slice));
        if order != Ordering::Equal {
            return order;
        }
    }
    Ordering::Equal
}

fn tokens(part: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in part.chars() {
        let separator = matches!(c, '.' | '_');
        let switch = cur.chars().last().is_some_and(|p| p.is_ascii_digit() != c.is_ascii_digit());
        if (separator || switch) && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        if !separator {
            cur.push(c.to_ascii_lowercase());
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn cmp_tokens(x: &[String], y: &[String]) -> Ordering {
    for i in 0..x.len().max(y.len()) {
        let order = match (x.get(i), y.get(i)) {
            (Some(p), Some(q)) => match (p.parse::<u64>(), q.parse::<u64>()) {
                (Ok(p), Ok(q)) => p.cmp(&q),
                (Ok(_), Err(_)) => Ordering::Greater,
                (Err(_), Ok(_)) => Ordering::Less,
                (Err(_), Err(_)) => match (qualifier(p), qualifier(q)) {
                    (Some(p), Some(q)) => p.cmp(&q),
                    (Some(_), None) => Ordering::Less,
                    (None, Some(_)) => Ordering::Greater,
                    (None, None) => p.cmp(q),
                },
            },
            (Some(p), None) => tail(p),
            (None, Some(q)) => tail(q).reverse(),
            (None, None) => Ordering::Equal,
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    Ordering::Equal
}

/// NeoForge/Forge `versionRange`: "[1,2)", "[1,)", "(,2]", "[1]", unions "[1,2),[3,)".
/// A bare version or "*" accepts anything, as in Maven. None when unreadable.
pub fn maven_contains(range: &str, v: &str) -> Option<bool> {
    let mut rest = range.trim();
    if !rest.starts_with(['[', '(']) {
        return Some(true);
    }
    let mut any = false;
    while !rest.is_empty() {
        let open = rest.chars().next()?;
        let end = rest.find([']', ')'])?;
        let close = rest[end..].chars().next()?;
        let body = &rest[1..end];
        any |= match body.split_once(',') {
            None => cmp_version(v, body) == Ordering::Equal,
            Some((lo, hi)) => {
                let (lo, hi) = (lo.trim(), hi.trim());
                let above = lo.is_empty() || match cmp_version(v, lo) {
                    Ordering::Greater => true,
                    Ordering::Equal => open == '[',
                    Ordering::Less => false,
                };
                let below = hi.is_empty() || match cmp_version(v, hi) {
                    Ordering::Less => true,
                    Ordering::Equal => close == ']',
                    Ordering::Greater => false,
                };
                above && below
            }
        };
        rest = rest[end + 1..].trim_start_matches([',', ' ']);
        if !rest.is_empty() && !rest.starts_with(['[', '(']) {
            return None;
        }
    }
    Some(any)
}

fn same_prefix(v: &str, base: &str, n: usize) -> bool {
    let n = n.min(base.split('.').count());
    let parts = |s: &str| s.split(['.', '-', '+']).take(n).map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    parts(v) == parts(base)
}

/// Fabric/Quilt predicate, space-separated and all must hold: "*", ">=1.2", "<2", "=1.2",
/// "^1.2" (same major), "~1.2" (same minor), "1.21.x" (wildcard), "1.2" (exact).
pub fn fabric_matches(predicate: &str, v: &str) -> Option<bool> {
    let mut all = true;
    for part in predicate.split_whitespace() {
        if part == "*" {
            continue;
        }
        let at = part.find(|c: char| !matches!(c, '<' | '>' | '=' | '^' | '~')).unwrap_or(part.len());
        let (op, ver) = part.split_at(at);
        // A trailing "-" only means "pre-releases count too".
        let ver = ver.trim_end_matches('-');
        if ver.is_empty() {
            return None;
        }
        all &= match op {
            ">=" => cmp_version(v, ver) != Ordering::Less,
            ">" => cmp_version(v, ver) == Ordering::Greater,
            "<=" => cmp_version(v, ver) != Ordering::Greater,
            "<" => cmp_version(v, ver) == Ordering::Less,
            "^" => cmp_version(v, ver) != Ordering::Less && same_prefix(v, ver, 1),
            "~" => cmp_version(v, ver) != Ordering::Less && same_prefix(v, ver, 2),
            "" | "=" if ver.split('.').any(|p| matches!(p, "x" | "X" | "*")) => {
                let fixed: Vec<&str> = ver.split('.').take_while(|p| !matches!(*p, "x" | "X" | "*")).collect();
                same_prefix(v, &fixed.join("."), fixed.len())
            }
            "" | "=" => cmp_version(v, ver) == Ordering::Equal,
            _ => return None,
        };
    }
    Some(all)
}

enum Range {
    Maven(String),
    /// Any one of these predicates.
    Fabric(Vec<String>),
}

impl Range {
    fn is_any(&self) -> bool {
        match self {
            Range::Maven(r) => !r.trim().starts_with(['[', '(']),
            Range::Fabric(any) => any.iter().any(|p| p.trim() == "*" || p.trim().is_empty()),
        }
    }

    /// None when the range or the version cannot be read: never report on a guess.
    fn contains(&self, version: &str) -> Option<bool> {
        if self.is_any() {
            return Some(true);
        }
        if version.is_empty() {
            return None;
        }
        match self {
            Range::Maven(r) => maven_contains(r, version),
            Range::Fabric(any) => {
                let results: Vec<Option<bool>> = any.iter().map(|p| fabric_matches(p, version)).collect();
                if results.contains(&Some(true)) {
                    Some(true)
                } else if results.contains(&None) {
                    None
                } else {
                    Some(false)
                }
            }
        }
    }

    /// "[1.2,)" and ">=1.2" read as "1.2+"; anything else stays as written.
    fn describe(&self) -> String {
        let raw = match self {
            Range::Maven(r) => r.trim().to_string(),
            Range::Fabric(any) => any.join(" | "),
        };
        let min = raw.strip_prefix('[').and_then(|r| r.strip_suffix(",)")).or_else(|| raw.strip_prefix(">="));
        match min {
            Some(v) if !v.contains([' ', ',', '|']) => format!("{v}+"),
            _ => raw,
        }
    }

    /// Version numbers written in the range, as candidates for guessing the game version.
    fn versions(&self) -> Vec<String> {
        let raw = match self {
            Range::Maven(r) => r.clone(),
            Range::Fabric(any) => any.join(" "),
        };
        raw.split(|c: char| "[](), <>=~^|".contains(c))
            .map(|s| s.trim_end_matches('-'))
            .filter(|s| s.starts_with(|c: char| c.is_ascii_digit()) && !s.contains(['x', 'X', '*']))
            .map(String::from)
            .collect()
    }
}

// -- reading jars -------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Fabric,
    Quilt,
    NeoForge,
    Forge,
}

impl Format {
    fn label(self) -> &'static str {
        match self {
            Format::Fabric => "Fabric",
            Format::Quilt => "Quilt",
            Format::NeoForge => "NeoForge",
            Format::Forge => "Forge",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Required,
    Breaks,
    Conflicts,
}

struct Dep {
    id: String,
    kind: Kind,
    range: Range,
    /// The mod author's own explanation (NeoForge "reason").
    reason: String,
}

struct Mod {
    id: String,
    name: String,
    version: String,
    /// The jar in the mods folder.
    file: String,
    /// The jar this mod was read from (a bundled jar for nested mods).
    jar: String,
    nested: bool,
    format: Format,
    provides: Vec<String>,
    deps: Vec<Dep>,
}

fn read_entry<R: Read + Seek>(zip: &mut ZipArchive<R>, name: &str) -> Option<Vec<u8>> {
    let mut entry = zip.by_name(name).ok()?;
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn read_text<R: Read + Seek>(zip: &mut ZipArchive<R>, name: &str) -> Option<String> {
    read_entry(zip, name).map(|b| String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string())
}

/// Some fabric.mod.json files have raw line breaks inside strings, which the loader accepts.
fn lenient_json(text: &str) -> Option<Value> {
    serde_json::from_str(&text.replace(['\n', '\r', '\t'], " ")).ok()
}

fn strings(v: &Value) -> Vec<String> {
    match v {
        Value::String(s) => vec![s.clone()],
        Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
        _ => vec!["*".into()],
    }
}

fn fabric_mod(json: &Value, file: &str, jar: &str, nested: bool) -> Option<Mod> {
    let id = json["id"].as_str()?;
    let mut deps = Vec::new();
    for (key, kind) in [("depends", Kind::Required), ("breaks", Kind::Breaks), ("conflicts", Kind::Conflicts)] {
        for (dep, range) in json[key].as_object().into_iter().flatten() {
            deps.push(Dep { id: dep.clone(), kind, range: Range::Fabric(strings(range)), reason: String::new() });
        }
    }
    Some(Mod {
        id: id.into(),
        name: json["name"].as_str().unwrap_or(id).into(),
        version: json["version"].as_str().unwrap_or("").into(),
        file: file.into(),
        jar: jar.into(),
        nested,
        format: Format::Fabric,
        provides: json["provides"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(String::from)).collect(),
        deps,
    })
}

fn quilt_mod(json: &Value, file: &str, jar: &str, nested: bool) -> Option<Mod> {
    let q = &json["quilt_loader"];
    let id = q["id"].as_str()?;
    let mut deps = Vec::new();
    for (key, kind) in [("depends", Kind::Required), ("breaks", Kind::Breaks)] {
        for d in q[key].as_array().into_iter().flatten() {
            if d["optional"] == true {
                continue;
            }
            let (dep, range) = match d {
                Value::String(s) => (s.as_str(), vec!["*".to_string()]),
                _ => (d["id"].as_str().unwrap_or(""), strings(&d["versions"])),
            };
            let dep = dep.rsplit(':').next().unwrap_or(dep);
            if !dep.is_empty() {
                deps.push(Dep { id: dep.into(), kind, range: Range::Fabric(range), reason: String::new() });
            }
        }
    }
    Some(Mod {
        id: id.into(),
        name: q["metadata"]["name"].as_str().unwrap_or(id).into(),
        version: q["version"].as_str().unwrap_or("").into(),
        file: file.into(),
        jar: jar.into(),
        nested,
        format: Format::Quilt,
        provides: strings(&q["provides"]).into_iter().filter(|p| p != "*").collect(),
        deps,
    })
}

fn toml_mods(t: &toml::Table, format: Format, file: &str, jar: &str, nested: bool, jar_version: &str) -> Vec<Mod> {
    let text = |v: Option<&toml::Value>| v.and_then(|v| v.as_str()).unwrap_or("").to_string();
    let mut mods = Vec::new();
    for m in t.get("mods").and_then(|v| v.as_array()).into_iter().flatten() {
        let Some(id) = m.get("modId").and_then(|v| v.as_str()) else { continue };
        let mut version = text(m.get("version"));
        if version.contains("${") {
            version = jar_version.into();
        }
        let mut deps = Vec::new();
        for d in t.get("dependencies").and_then(|v| v.get(id)).and_then(|v| v.as_array()).into_iter().flatten() {
            let kind = match (text(d.get("type")).to_lowercase().as_str(), d.get("mandatory").and_then(|v| v.as_bool())) {
                ("required", _) | ("", Some(true)) => Kind::Required,
                ("incompatible", _) => Kind::Breaks,
                ("discouraged", _) => Kind::Conflicts,
                _ => continue,
            };
            // Server-only dependencies do not matter for a game client.
            if text(d.get("side")).eq_ignore_ascii_case("server") {
                continue;
            }
            let Some(dep) = d.get("modId").and_then(|v| v.as_str()) else { continue };
            deps.push(Dep { id: dep.into(), kind, range: Range::Maven(text(d.get("versionRange"))), reason: text(d.get("reason")) });
        }
        mods.push(Mod {
            id: id.into(),
            name: m.get("displayName").and_then(|v| v.as_str()).unwrap_or(id).into(),
            version,
            file: file.into(),
            jar: jar.into(),
            nested,
            format,
            provides: Vec::new(),
            deps,
        });
    }
    mods
}

/// Every mod in a jar, including the ones bundled inside it (jar-in-jar).
/// True when the jar says it is a NeoForge/Forge library, which needs no mod metadata.
fn scan_jar<R: Read + Seek>(mut zip: ZipArchive<R>, file: &str, jar: &str, depth: u8, out: &mut Vec<Mod>) -> bool {
    let nested = depth > 0;
    let mut inner: Vec<String> = Vec::new();
    if let Some(json) = read_text(&mut zip, "fabric.mod.json").and_then(|s| lenient_json(&s)) {
        out.extend(fabric_mod(&json, file, jar, nested));
        inner.extend(json["jars"].as_array().into_iter().flatten().filter_map(|j| j["file"].as_str().map(String::from)));
    }
    if let Some(json) = read_text(&mut zip, "quilt.mod.json").and_then(|s| lenient_json(&s)) {
        out.extend(quilt_mod(&json, file, jar, nested));
        inner.extend(strings(&json["quilt_loader"]["jars"]).into_iter().filter(|j| j != "*"));
    }
    let manifest = read_text(&mut zip, "META-INF/MANIFEST.MF").unwrap_or_default();
    let jar_version = manifest.lines()
        .find_map(|l| l.strip_prefix("Implementation-Version:").map(|v| v.trim().to_string()))
        .unwrap_or_default();
    for (path, format) in [("META-INF/neoforge.mods.toml", Format::NeoForge), ("META-INF/mods.toml", Format::Forge)] {
        if let Some(table) = read_text(&mut zip, path).and_then(|s| s.parse::<toml::Table>().ok()) {
            out.extend(toml_mods(&table, format, file, jar, nested, &jar_version));
        }
    }
    if let Some(meta) = read_text(&mut zip, "META-INF/jarjar/metadata.json").and_then(|s| lenient_json(&s)) {
        inner.extend(meta["jars"].as_array().into_iter().flatten().filter_map(|j| j["path"].as_str().map(String::from)));
    }
    if depth < 3 {
        for path in inner {
            let name = path.rsplit('/').next().unwrap_or(&path).to_string();
            if let Some(z) = read_entry(&mut zip, &path).and_then(|b| ZipArchive::new(Cursor::new(b)).ok()) {
                scan_jar(z, file, &name, depth + 1, out);
            }
        }
    }
    manifest.contains("FMLModType:")
}

/// The mods in one jar of the mods folder, and whether it is a library; None when damaged.
fn read_jar(path: &Path) -> (String, Option<(Vec<Mod>, bool)>) {
    let file = path.file_name().map_or_else(String::new, |f| f.to_string_lossy().into_owned());
    let found = fs::File::open(path).ok().and_then(|f| ZipArchive::new(BufReader::new(f)).ok()).map(|zip| {
        let mut mods = Vec::new();
        let library = scan_jar(zip, &file, &file, 0, &mut mods);
        (mods, library)
    });
    (file, found)
}

/// Every mod ID a jar declares or provides, bundled mods included.
pub fn mod_ids(path: &Path) -> Vec<String> {
    let (_, found) = read_jar(path);
    found.map(|(mods, _)| mods.into_iter().flat_map(|m| std::iter::once(m.id).chain(m.provides)).collect()).unwrap_or_default()
}

/// Files in `dir` whose name ends with `suffix` (any case), sorted.
fn files_ending(dir: &Path, suffix: &str) -> Vec<PathBuf> {
    let mut list: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.is_file() && p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().ends_with(suffix)))
        .collect();
    list.sort();
    list
}

fn jars(dir: &Path) -> Vec<PathBuf> {
    files_ending(dir, ".jar")
}


// -- the game -----------------------------------------------------------------

fn accepts(loader: &str, format: Format, connector: bool) -> bool {
    match loader {
        "fabric" => format == Format::Fabric,
        "quilt" => matches!(format, Format::Fabric | Format::Quilt),
        // NeoForge for 1.20.1 still reads mods.toml; Sinytra Connector runs Fabric mods.
        "neoforge" => matches!(format, Format::NeoForge | Format::Forge) || (connector && format == Format::Fabric),
        "forge" => format == Format::Forge,
        _ => true,
    }
}

fn label(loader: &str) -> &str {
    match loader {
        "neoforge" => "NeoForge",
        "fabric" => "Fabric",
        "forge" => "Forge",
        "quilt" => "Quilt",
        other => other,
    }
}

fn arg<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = line.split_once(key)?.1.trim_start_matches([',', ' ']);
    let end = rest.find([',', ']', ' ']).unwrap_or(rest.len());
    (end > 0).then(|| &rest[..end])
}

/// Loader, loader version and Minecraft version, from the start of latest.log.
fn launch_info(log: &str) -> (String, String, String) {
    let (mut loader, mut version, mut minecraft) = (String::new(), String::new(), String::new());
    for line in log.lines().take(500) {
        // Fabric and Quilt: "Loading Minecraft 1.21.1 with Fabric Loader 0.16.9"
        if let Some((_, rest)) = line.split_once("Loading Minecraft ") {
            if let [mc, "with", name, "Loader", v, ..] = rest.split_whitespace().collect::<Vec<_>>().as_slice() {
                minecraft = mc.to_string();
                loader = name.to_lowercase();
                version = v.to_string();
            }
        }
        // NeoForge and Forge pass their versions as launch arguments.
        if let Some(v) = arg(line, "--fml.neoForgeVersion") {
            loader = "neoforge".into();
            version = v.into();
        } else if let Some(v) = arg(line, "--fml.forgeVersion").filter(|_| loader.is_empty()) {
            loader = "forge".into();
            version = v.into();
        }
        if let Some(v) = arg(line, "--fml.mcVersion") {
            minecraft = v.into();
        }
    }
    (loader, version, minecraft)
}

/// What the game itself provides: (name, version known for this game).
fn builtin<'a>(id: &str, loader: &str, loader_version: &'a str, minecraft: &'a str) -> Option<(&'static str, &'a str)> {
    let when = |name: &str| if loader == name { loader_version } else { "" };
    match id {
        "minecraft" => Some(("Minecraft", minecraft)),
        "neoforge" => Some(("NeoForge", when("neoforge"))),
        "forge" => Some(("Forge", when("forge"))),
        "fabricloader" | "fabric-loader" => Some(("Fabric Loader", when("fabric"))),
        "quilt_loader" => Some(("Quilt Loader", when("quilt"))),
        "java" | "javafml" | "lowcodefml" | "fml" | "mixinextras" => Some(("", "")),
        _ => None,
    }
}

/// "A", "A and B", "A, B and C", "A, B and 7 more".
fn name_list(list: &[String], l: Lang) -> String {
    let and = l.t("and", "e");
    match list {
        [one] => one.clone(),
        [rest @ .., last] if list.len() <= 3 => format!("{} {and} {last}", rest.join(", ")),
        [a, b, rest @ ..] => say(l, format!("{a}, {b} and {} more", rest.len()), format!("{a}, {b} e mais {}", rest.len())),
        [] => String::new(),
    }
}

/// `disabled`: mods in jars renamed to .jar.disabled (by a launcher such as Prism).
#[allow(clippy::too_many_arguments)]
fn check_mods(
    mods: &[Mod], disabled: &[Mod], files: &[String], libraries: &[String], loader: &str, loader_version: &str, minecraft: &str, guessed: bool, l: Lang,
) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut push = |level: &'static str, text: String, mut fixes: Vec<Fix>, auto: bool| {
        fixes.dedup();
        if !out.iter().any(|f: &Finding| f.text == text) {
            out.push(Finding { level, text, fixes, auto });
        }
    };
    let disable = |file: &str| Fix::Disable { file: file.into() };
    let update = |file: &str| Fix::Update { file: file.into() };
    // A missing mod is one problem however many mods need it. Key: the disabled jar that
    // has it, else the mod ID; value: who needs it.
    let mut missing: BTreeMap<(Option<&str>, &str), Vec<String>> = BTreeMap::new();
    let connector = mods.iter().any(|m| m.id == "connector");
    let fits = |m: &Mod| accepts(loader, m.format, connector);

    for file in files {
        let own: Vec<&Mod> = mods.iter().filter(|m| !m.nested && &m.file == file).collect();
        // A jar that only bundles other mods, or a declared library, is fine as it is.
        let bundle = libraries.contains(file) || mods.iter().any(|m| &m.file == file);
        if own.is_empty() && !bundle {
            push("warn", say(l,
                format!("{file} is not recognized as a mod. If the game does not start, remove it."),
                format!("{file} não foi reconhecido como mod. Se o jogo não abrir, remova.")), vec![disable(file)], false);
        } else if !own.is_empty() && !own.iter().any(|m| fits(m)) {
            let mut kinds: Vec<&str> = own.iter().map(|m| m.format.label()).collect();
            kinds.dedup();
            let (name, kinds, game) = (&own[0].name, kinds.join("/"), label(loader));
            push("error", say(l,
                format!("{name} ({file}) is a {kinds} mod, but this game uses {game}. Remove it or get the {game} version."),
                format!("{name} ({file}) é um mod para {kinds}, mas este jogo usa {game}. Remova ou baixe a versão para {game}.")),
                vec![update(file), disable(file)], false);
        }
    }

    let active: Vec<&Mod> = mods.iter().filter(|m| fits(m)).collect();
    let mut installed: HashMap<&str, Vec<&Mod>> = HashMap::new();
    for m in &active {
        installed.entry(m.id.as_str()).or_default().push(m);
        for p in &m.provides {
            installed.entry(p.as_str()).or_default().push(m);
        }
    }

    let mut copies: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for m in active.iter().filter(|m| !m.nested) {
        let list = copies.entry(m.id.as_str()).or_default();
        if !list.contains(&m.file.as_str()) {
            list.push(&m.file);
        }
    }
    for (id, list) in copies.iter().filter(|(_, list)| list.len() > 1) {
        let name = installed.get(id).map_or(*id, |m| m[0].name.as_str());
        let (n, files) = (list.len(), list.join(", "));
        // Keep the newest copy, disable the rest.
        let version = |file: &str| active.iter().find(|m| !m.nested && m.file == file && m.id == *id).map_or("", |m| m.version.as_str());
        let mut newest_first = list.clone();
        newest_first.sort_by(|a, b| cmp_version(version(b), version(a)));
        push("error", say(l,
            format!("{name} is installed {n} times ({files}). Keep only one."),
            format!("{name} está instalado {n} vezes ({files}). Deixe só um.")),
            newest_first[1..].iter().map(|f| disable(f)).collect(), true);
    }

    for m in &active {
        let who = if m.nested {
            say(l, format!("{} (inside {})", m.name, m.file), format!("{} (dentro de {})", m.name, m.file))
        } else {
            m.name.clone()
        };
        for dep in &m.deps {
            let range = dep.range.describe();
            if let Some((what, have)) = builtin(&dep.id, loader, loader_version, minecraft) {
                // NeoForge/Forge also load mods made for 1.21 on its hotfix 1.21.1.
                let hotfix = dep.id == "minecraft" && matches!(dep.range, Range::Maven(_))
                    && have.rsplit_once('.').is_some_and(|(base, _)| base.contains('.') && dep.range.contains(base) == Some(true));
                if dep.kind == Kind::Required && dep.range.contains(have) == Some(false) && !hotfix {
                    let level = if dep.id == "minecraft" && guessed { "warn" } else { "error" };
                    // Another version of the mod may fit this Minecraft; a newer loader is a launcher setting.
                    let fixes = if dep.id == "minecraft" { vec![update(&m.file), disable(&m.file)] } else { vec![disable(&m.file)] };
                    push(level, say(l,
                        format!("{who} needs {what} {range}, but this game has {have}."),
                        format!("{who} precisa de {what} {range}, mas este jogo tem {have}.")), fixes, false);
                }
                continue;
            }
            let found = installed.get(dep.id.as_str());
            match dep.kind {
                Kind::Required => match found {
                    None => {
                        let off = disabled.iter().find(|d| d.id == dep.id || d.provides.contains(&dep.id));
                        let key = off.map_or((None, dep.id.as_str()), |o| (Some(o.file.as_str()), ""));
                        let list = missing.entry(key).or_default();
                        if !list.contains(&who) {
                            list.push(who.clone());
                        }
                    }
                    Some(list) if list.iter().all(|i| dep.range.contains(&i.version) == Some(false)) => {
                        let (name, version) = (&list[0].name, &list[0].version);
                        push("error", say(l,
                            format!("{who} needs {name} {range}, but {version} is installed."),
                            format!("{who} precisa de {name} {range}, mas está instalada a {version}.")),
                            vec![update(&list[0].file)], true);
                    }
                    Some(_) => {}
                },
                Kind::Breaks | Kind::Conflicts => {
                    let other = found.and_then(|list| list.iter().find(|i| i.id != m.id && dep.range.contains(&i.version) == Some(true)));
                    if let Some(other) = other {
                        let name = &other.name;
                        // The author's words, as written in the mod.
                        let why = match dep.reason.trim() {
                            "" => String::new(),
                            reason => format!(" \"{reason}\""),
                        };
                        let fixes = vec![disable(&m.file), disable(&other.file)];
                        if dep.kind == Kind::Breaks {
                            push("error", say(l,
                                format!("{who} does not work together with {name}. Remove one of them.{why}"),
                                format!("{who} não funciona junto com {name}. Remova um dos dois.{why}")), fixes, false);
                        } else {
                            push("warn", say(l,
                                format!("{who} may have problems with {name}.{why}"),
                                format!("{who} pode dar problema com {name}.{why}")), fixes, false);
                        }
                    }
                }
            }
        }
    }
    for ((file, id), list) in missing {
        let who = name_list(&list, l);
        let (needs, precisa) = if list.len() == 1 { ("needs", "precisa") } else { ("need", "precisam") };
        match file {
            Some(file) => {
                // The jar's own mod, not the bundled part that was asked for.
                let name = disabled.iter().find(|d| !d.nested && d.file == file).map_or(file, |d| d.name.as_str());
                push("error", say(l,
                    format!("{who} {needs} {name}, which is disabled ({file})."),
                    format!("{who} {precisa} de {name}, que está desativado ({file}).")),
                    vec![Fix::Enable { file: file.into() }], true)
            }
            None => push("error", say(l,
                format!("{who} {needs} \"{id}\", which is not installed."),
                format!("{who} {precisa} de \"{id}\", que não está instalado.")),
                vec![Fix::Install { id: id.into() }], true),
        }
    }
    out.sort_by_key(|f| f.level != "error");
    out
}

// -- crashes ------------------------------------------------------------------

/// Mod names by id and by jar file name, to turn log text into names people know.
#[derive(Default)]
struct Names {
    ids: HashMap<String, String>,
    jars: HashMap<String, String>,
    /// Name to the jar in the mods folder.
    files: HashMap<String, String>,
}

impl Names {
    fn new(mods: &[Mod]) -> Names {
        let mut names = Names::default();
        for m in mods {
            names.ids.entry(m.id.clone()).or_insert_with(|| m.name.clone());
            names.jars.entry(m.jar.to_lowercase()).or_insert_with(|| m.name.clone());
            names.files.entry(m.name.clone()).or_insert_with(|| m.file.clone());
        }
        names
    }
    fn id(&self, id: &str) -> Option<&str> {
        self.ids.get(id).map(String::as_str)
    }
    fn jar(&self, file: &str) -> Option<&str> {
        self.jars.get(&file.to_lowercase()).map(String::as_str)
    }
}

/// Lines in latest.log (lowercase) that mean the game did not start or crashed.
const INCOMPATIBLE: [&str; 4] = [
    "some of your mods are incompatible", "incompatible mod set", "incompatible mods found",
    "missing or unsupported mandatory dependencies",
];
const LOAD_FAILED: [&str; 5] = [
    "mod loading has failed", "mod loading failures have occurred", "could not execute entrypoint",
    "error during pre-loading phase", "loading errors encountered",
];
const CRASHED: [&str; 8] = [
    "unreported exception thrown", "game crashed!", "minecraft has crashed", "encountered an unexpected exception",
    "failed to start the minecraft server", "exception in thread \"main\"", "/fatal]", "outofmemoryerror",
];

/// Lines worth showing: the loader's own explanation, the exception and its cause.
const KEYS: [&str; 16] = [
    "Description:", "Failure message", "Exception message", "Mod loading issue", "Caused by", "requires",
    "is not installed", "incompatible", "Mod ID:", "provided by", "Suspected Mod", "- Replace", "- Install",
    "- Remove", "OutOfMemoryError", "class file version",
];

fn captures<'a>(line: &'a str, prefix: &str, stop: fn(char) -> bool) -> Vec<&'a str> {
    line.match_indices(prefix)
        .filter_map(|(i, _)| {
            let rest = &line[i + prefix.len()..];
            let end = rest.find(stop).unwrap_or(rest.len());
            (end > 0).then(|| &rest[..end])
        })
        .collect()
}

/// Without the "[12:00:00] [main/ERROR]: " prefix.
fn clean(raw: &str) -> &str {
    let line = raw.trim();
    match line.starts_with('[') {
        true => line.split_once("]: ").map_or(line, |(_, rest)| rest.trim()),
        false => line,
    }
}

fn suspects(block: &[&str], names: &Names) -> Vec<String> {
    // Named by the loader come first, then mods found in the stack trace.
    let (mut named, mut traced) = (Vec::new(), Vec::new());
    for raw in block {
        let line = clean(raw);
        for id in captures(line, "provided by '", |c| c == '\'').into_iter()
            .chain(captures(line, "Mod loading issue for: ", char::is_whitespace))
            .chain(captures(line, "Requested by: '", |c| c == '\''))
        {
            named.push(names.id(id).unwrap_or(id).to_string());
        }
        // Fabric: - Mod 'Sodium' (sodium) 0.6 requires ... of 'Fabric API' (fabric-api)
        if line.starts_with("- ") {
            for (i, _) in line.match_indices("' (") {
                if let Some(start) = line[..i].rfind('\'') {
                    named.push(line[start + 1..i].to_string());
                }
            }
        }
        if let Some(frame) = line.strip_prefix("at ") {
            for id in captures(frame, "TRANSFORMER/", |c| c == '@' || c == '/') {
                traced.extend(names.id(id).map(String::from));
            }
            // Mixin handlers carry the mod id: handler$zza000$sodium$onRender, md1a2b3c$sodium$...
            let method = frame.split('(').next().unwrap_or("").rsplit('.').next().unwrap_or("");
            let parts: Vec<&str> = method.split('$').collect();
            let mixin = ["handler", "redirect", "modify", "localvar", "wrapOperation", "wrapWithCondition"].contains(&parts[0])
                || (parts[0].len() == 8 && parts[0].starts_with("md"));
            if mixin {
                traced.extend(parts[1..].iter().take(2).filter_map(|p| names.id(p)).map(String::from));
            }
        }
        // On a stack frame "from mod" only lists who changed that class; elsewhere it names a failing mixin.
        for id in captures(line, "from mod ", |c| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')) {
            if !line.starts_with("at ") {
                traced.extend(names.id(id).map(String::from));
            }
        }
        for (i, _) in line.match_indices(".jar") {
            let start = line[..i].rfind(['[', '/', ' ', '\\']).map_or(0, |s| s + 1);
            traced.extend(names.jar(&line[start..i + 4]).map(String::from));
        }
    }
    let game = ["minecraft", "neoforge", "forge", "fabricloader", "java", "Minecraft", "NeoForge", "Forge"];
    let mut out: Vec<String> = Vec::new();
    for name in named.into_iter().chain(traced) {
        if !game.contains(&name.as_str()) && !out.contains(&name) {
            out.push(name);
        }
    }
    out.truncate(5);
    out
}

fn key_lines(block: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut take_next = false;
    for raw in block {
        let line = clean(raw);
        if line.is_empty() {
            continue;
        }
        if line.starts_with("at ") || line.starts_with("...") {
            take_next = false;
            continue;
        }
        if take_next || KEYS.iter().any(|k| line.contains(k)) {
            let line: String = line.chars().take(300).collect();
            if !out.contains(&line) {
                out.push(line);
            }
        }
        // The exception under "Description:" and the reason under "Failure message:".
        take_next = ["Description:", "Failure message", "Unreported exception thrown"].iter().any(|k| line.contains(k));
        if out.len() >= 12 {
            break;
        }
    }
    out
}

fn summarize(block: &[&str], l: Lang) -> String {
    let text = block.join("\n");
    let low = text.to_ascii_lowercase();
    let java = text.split_once("class file version ")
        .and_then(|(_, r)| r.split('.').next()?.trim().parse::<u32>().ok())
        .filter(|v| *v > 44);
    if let Some(v) = java {
        let n = v - 44;
        return say(l,
            format!("A mod needs Java {n} or newer. Choose a newer Java in your launcher."),
            format!("Um mod precisa do Java {n} ou mais novo. Escolha um Java mais novo no seu launcher."));
    }
    if low.contains("outofmemoryerror") {
        return l.t("The game ran out of memory. Give it more RAM in your launcher.", "O jogo ficou sem memória. Aumente a RAM no seu launcher.").into();
    }
    if INCOMPATIBLE.iter().any(|m| low.contains(m)) {
        return l.t("The game did not start: some mods are incompatible with the game or with each other.",
            "O jogo não abriu: alguns mods são incompatíveis com o jogo ou entre si.").into();
    }
    if LOAD_FAILED.iter().any(|m| low.contains(m)) {
        return l.t("The game did not start: a mod failed while loading.", "O jogo não abriu: um mod falhou ao carregar.").into();
    }
    match block.iter().find_map(|x| x.strip_prefix("Description: ")) {
        Some(d) => say(l, format!("The game crashed ({d})."), format!("O jogo travou e fechou ({d}).")),
        None => l.t("The game crashed.", "O jogo travou e fechou.").into(),
    }
}

/// Summary, suspected mods and key lines; None for a log without a crash.
fn analyze(text: &str, report: bool, names: &Names, l: Lang) -> Option<(String, Vec<String>, Vec<String>)> {
    let all: Vec<&str> = text.lines().collect();
    let block = if report {
        // The mod list further down names every mod: leave it out.
        let end = all.iter().position(|x| x.starts_with("-- System Details --")).unwrap_or(all.len());
        &all[..end]
    } else {
        let start = all.iter().position(|x| {
            let low = x.to_ascii_lowercase();
            INCOMPATIBLE.iter().chain(&LOAD_FAILED).chain(&CRASHED).any(|m| low.contains(m))
        })?;
        &all[start..(start + 200).min(all.len())]
    };
    Some((summarize(block, l), suspects(block, names), key_lines(block)))
}

/// A crash of Java itself (hs_err_pid*.log), usually in a graphics driver.
fn native_crash(text: &str, l: Lang) -> (String, Vec<String>, Vec<String>) {
    let frame = text.lines().skip_while(|x| !x.contains("Problematic frame:")).nth(1)
        .map(|x| x.trim_start_matches('#').trim().to_string());
    let lib = frame.as_deref().and_then(|f| f.split_once('['))
        .map(|(_, r)| r.split(['+', ']']).next().unwrap_or("").to_lowercase())
        .unwrap_or_default();
    let driver = ["atio", "amd", "nvoglv", "nvd3d", "ig9icd", "ig7icd", "igxe", "igc"].iter().any(|d| lib.starts_with(d));
    let summary = if driver {
        say(l,
            format!("Java crashed inside the graphics driver ({lib}). Update the graphics driver; shaders and rendering mods can trigger this."),
            format!("O Java travou dentro do driver de vídeo ({lib}). Atualize o driver de vídeo; shaders e mods de renderização podem causar isso."))
    } else {
        say(l,
            format!("Java itself crashed ({lib}). Usually a driver, an overlay program or a mod with native code."),
            format!("O próprio Java travou ({lib}). Geralmente é driver, programa de sobreposição ou mod com código nativo."))
    };
    (summary, Vec::new(), frame.into_iter().collect())
}

fn newest(dir: &Path, keep: fn(&str) -> bool) -> Option<(PathBuf, SystemTime)> {
    fs::read_dir(dir).ok()?.flatten()
        .filter(|e| keep(&e.file_name().to_string_lossy()))
        .filter_map(|e| Some((e.path(), e.metadata().ok()?.modified().ok()?)))
        .max_by_key(|(_, t)| *t)
}

fn read_lossy(path: &Path) -> Option<String> {
    fs::read(path).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

fn find_crash(game: &Path, log: Option<&(String, SystemTime)>, names: &Names, l: Lang) -> Option<Crash> {
    let make = |path: &Path, time: SystemTime, old: bool, (summary, suspects, lines): (String, Vec<String>, Vec<String>)| Crash {
        file: path.strip_prefix(game).unwrap_or(path).display().to_string(),
        modified: time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64),
        old,
        summary,
        suspects: suspects.into_iter().map(|name| Suspect { file: names.files.get(&name).cloned(), name }).collect(),
        lines,
    };
    // Part of the last launch: the log names the file, or the log ended right after it.
    let recent = |path: &Path, time: SystemTime| match log {
        None => true,
        Some((text, log_time)) => {
            path.file_name().is_some_and(|n| text.contains(&*n.to_string_lossy()))
                || log_time.duration_since(time).map_or(true, |d| d < Duration::from_secs(600))
        }
    };
    let report = newest(&game.join("crash-reports"), |n| n.ends_with(".txt"));
    if let Some((path, time)) = &report {
        if recent(path, *time) {
            return analyze(&read_lossy(path)?, true, names, l).map(|found| make(path, *time, false, found));
        }
    }
    if let Some((path, time)) = newest(game, |n| n.starts_with("hs_err_pid") && n.ends_with(".log")) {
        if recent(&path, time) {
            return Some(make(&path, time, false, native_crash(&read_lossy(&path)?, l)));
        }
    }
    if let Some((text, time)) = log {
        if let Some(found) = analyze(text, false, names, l) {
            return Some(make(&game.join("logs").join("latest.log"), *time, false, found));
        }
    }
    let (path, time) = report?;
    analyze(&read_lossy(&path)?, true, names, l).map(|found| make(&path, time, true, found))
}

pub(crate) fn no_game(l: Lang) -> String {
    l.t(
        "No mods, logs or crash reports here. Choose the game folder (the one with the mods folder) or the mods folder.",
        "Não há mods, logs nem relatórios de crash aqui. Escolha a pasta do jogo (a que tem a pasta mods) ou a própria pasta mods.",
    ).into()
}

/// The game folder and its mods folder, from a game folder, a launcher instance or a mods folder.
pub fn locate(folder: &Path) -> Option<(PathBuf, Option<PathBuf>)> {
    if folder.join("mods").is_dir() {
        return Some((folder.to_path_buf(), Some(folder.join("mods"))));
    }
    // Prism and MultiMC keep the game in a subfolder of the instance.
    if let Some(inner) = [".minecraft", "minecraft"].iter().map(|s| folder.join(s)).find(|p| p.is_dir()) {
        return Some(locate(&inner).unwrap_or((inner, None)));
    }
    if !jars(folder).is_empty() {
        return Some((folder.parent().unwrap_or(folder).to_path_buf(), Some(folder.to_path_buf())));
    }
    (folder.join("logs").is_dir() || folder.join("crash-reports").is_dir()).then(|| (folder.to_path_buf(), None))
}

/// Loader, loader version and Minecraft version written when the game was set up: a
/// modpack's modrinth.index.json (kept by this app) or Prism's mmc-pack.json.
fn instance_info(game: &Path) -> (String, String, String) {
    let read = |p: PathBuf| read_lossy(&p).and_then(|t| lenient_json(&t));
    let mut out = (String::new(), String::new(), String::new());
    if let Some(index) = read(game.join("modrinth.index.json")) {
        let d = &index["dependencies"];
        out.2 = d["minecraft"].as_str().unwrap_or("").into();
        for (key, loader) in [("neoforge", "neoforge"), ("forge", "forge"), ("fabric-loader", "fabric"), ("quilt-loader", "quilt")] {
            if let Some(v) = d[key].as_str() {
                (out.0, out.1) = (loader.into(), v.into());
            }
        }
    } else if let Some(pack) = game.parent().and_then(|p| read(p.join("mmc-pack.json"))) {
        for c in pack["components"].as_array().into_iter().flatten() {
            let v = c["version"].as_str().unwrap_or("").to_string();
            match c["uid"].as_str().unwrap_or("") {
                "net.minecraft" => out.2 = v,
                "net.neoforged" => (out.0, out.1) = ("neoforge".into(), v),
                "net.minecraftforge" => (out.0, out.1) = ("forge".into(), v),
                "net.fabricmc.fabric-loader" => (out.0, out.1) = ("fabric".into(), v),
                "org.quiltmc.quilt-loader" => (out.0, out.1) = ("quilt".into(), v),
                _ => {}
            }
        }
    }
    out
}

/// Checks a game folder, or its mods folder, before playing, and explains the last crash.
pub fn diagnose(folder: &Path, l: Lang) -> Result<Diagnosis, String> {
    let (game, mods_dir) = locate(folder).ok_or_else(|| no_game(l))?;

    // Jars are read on all cores; chunks keep the folder order.
    let paths = mods_dir.as_deref().map(jars).unwrap_or_default();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
    let scanned: Vec<_> = std::thread::scope(|s| {
        let workers: Vec<_> = paths.chunks(paths.len().div_ceil(threads).max(1))
            .map(|chunk| s.spawn(move || chunk.iter().map(|p| read_jar(p)).collect::<Vec<_>>()))
            .collect();
        workers.into_iter().flat_map(|w| w.join().unwrap_or_default()).collect()
    });
    let mut problems = Vec::new();
    let (mut mods, mut files, mut libraries) = (Vec::new(), Vec::new(), Vec::new());
    for (file, found) in scanned {
        match found {
            Some((found, library)) => {
                mods.extend(found);
                if library {
                    libraries.push(file.clone());
                }
                files.push(file);
            }
            None => problems.push(Finding { level: "error", text: say(l,
                format!("{file} is damaged and cannot be opened. Download it again."),
                format!("{file} está danificado e não abre. Baixe de novo.")),
                fixes: vec![Fix::Disable { file }], auto: true }),
        }
    }
    let disabled: Vec<Mod> = mods_dir.as_deref().map(|d| files_ending(d, ".jar.disabled")).unwrap_or_default().iter()
        .flat_map(|p| read_jar(p).1.map(|(m, _)| m).unwrap_or_default())
        .collect();

    let log_path = game.join("logs").join("latest.log");
    let log = read_lossy(&log_path).zip(fs::metadata(&log_path).and_then(|m| m.modified()).ok());
    let (mut loader, mut loader_version, mut minecraft) = log.as_ref().map(|(text, _)| launch_info(text)).unwrap_or_default();
    let setup = instance_info(&game);
    if loader.is_empty() {
        (loader, loader_version) = (setup.0, setup.1);
    }
    if minecraft.is_empty() {
        minecraft = setup.2;
    }
    if minecraft.is_empty() {
        let report = newest(&game.join("crash-reports"), |n| n.ends_with(".txt")).and_then(|(p, _)| read_lossy(&p));
        minecraft = report.as_deref().and_then(|r| r.lines().find_map(|x| x.trim().strip_prefix("Minecraft Version: ")))
            .unwrap_or("").to_string();
    }
    if loader.is_empty() {
        // The loader most jars are made for; ties go to the first in this order.
        let mut best = 0;
        for candidate in ["fabric", "forge", "neoforge", "quilt"] {
            let n = files.iter().filter(|f| mods.iter().any(|m| !m.nested && &m.file == *f && accepts(candidate, m.format, false))).count();
            if n > best {
                best = n;
                loader = candidate.into();
            }
        }
    }
    let mut guessed = false;
    if minecraft.is_empty() {
        // The version that most mods accept.
        let connector = mods.iter().any(|m| m.id == "connector");
        let wants: Vec<&Range> = mods.iter()
            .filter(|m| !m.nested && accepts(&loader, m.format, connector))
            .flat_map(|m| m.deps.iter().filter(|d| d.id == "minecraft" && d.kind == Kind::Required).map(|d| &d.range))
            .collect();
        let mut best: Option<(usize, String)> = None;
        for candidate in wants.iter().flat_map(|r| r.versions()) {
            let n = wants.iter().filter(|r| r.contains(&candidate) == Some(true)).count();
            let better = best.as_ref().is_none_or(|(m, v)| n > *m || (n == *m && cmp_version(&candidate, v) == Ordering::Greater));
            if better {
                best = Some((n, candidate));
            }
        }
        if let Some((_, v)) = best.filter(|(n, _)| *n > 0 && n * 2 >= wants.len()) {
            minecraft = v;
            guessed = true;
        }
    }

    problems.extend(check_mods(&mods, &disabled, &files, &libraries, &loader, &loader_version, &minecraft, guessed, l));
    problems.sort_by_key(|f| f.level != "error");
    let crash = find_crash(&game, log.as_ref(), &Names::new(&mods), l);
    Ok(Diagnosis {
        loader: label(&loader).into(),
        loader_version,
        minecraft,
        minecraft_guessed: guessed,
        mods: files.len(),
        problems,
        crash,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn versions() {
        use Ordering::*;
        for (a, b, want) in [
            ("1.21.1", "1.21", Greater), ("1.21", "1.21.0", Equal), ("0.5.3+mc1.21", "0.5.3", Equal),
            ("1.0.0-beta.1", "1.0.0", Less), ("1.0.0-rc.1", "1.0.0-beta.2", Greater), ("21.1.77", "21.1.9", Greater),
            ("26.3", "1.21.11", Greater), ("26.3-rc-1", "26.3", Less), ("13.0.8-neoforge", "13.0.8", Equal),
            ("1.21.1-3.9.3", "1.21-2.29.17", Greater), ("1.21-2.9.0", "1.21-2.29.17", Less),
        ] {
            assert_eq!(cmp_version(a, b), want, "{a} vs {b}");
        }
        assert_eq!(maven_contains("[21.1.0,)", "21.1.77"), Some(true));
        assert_eq!(maven_contains("[1.21.1,1.21.2)", "1.21.2"), Some(false));
        assert_eq!(maven_contains("(,2.0]", "2.0"), Some(true));
        assert_eq!(maven_contains("[1,2),[3,)", "2.5"), Some(false));
        assert_eq!(maven_contains("1.0", "0.1"), Some(true));
        assert_eq!(fabric_matches(">=0.16.0 <0.17", "0.16.9"), Some(true));
        assert_eq!(fabric_matches("~1.21.1", "1.21.4"), Some(true));
        assert_eq!(fabric_matches("~1.21.1", "1.22"), Some(false));
        assert_eq!(fabric_matches("1.21.x", "1.21.11"), Some(true));
        assert_eq!(fabric_matches("1.21.x", "1.20.1"), Some(false));
        assert_eq!(fabric_matches(">=1.21.2-", "1.21.1"), Some(false));
        assert_eq!(fabric_matches("^2.1", "3.0"), Some(false));
        assert_eq!(Range::Fabric(vec![">=2.0".into()]).describe(), "2.0+");
        assert_eq!(Range::Maven("[13.0.6,)".into()).describe(), "13.0.6+");
    }

    fn jar(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in entries {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn fabric(json: &str) -> Vec<u8> {
        jar(&[("fabric.mod.json", json.as_bytes())])
    }

    #[test]
    fn game_folder() {
        let game = std::env::temp_dir().join(format!("mcd-doctor-{}", std::process::id()));
        let _ = fs::remove_dir_all(&game);
        fs::create_dir_all(game.join("mods")).unwrap();
        fs::create_dir_all(game.join("logs")).unwrap();
        let inner = fabric(r#"{"id":"inner","version":"1.0"}"#);
        let files: Vec<(&str, Vec<u8>)> = vec![
            ("alpha.jar", fabric(r#"{"id":"alpha","name":"Alpha","version":"1.0","depends":{"beta":">=2.0","minecraft":"~1.21.1","inner":"*","fabricloader":">=0.17"},"breaks":{"gamma":"*"}}"#)),
            ("alpha-old.jar", fabric(r#"{"id":"alpha","name":"Alpha","version":"0.9"}"#)),
            ("beta.jar", fabric(r#"{"id":"beta","name":"Beta","version":"1.5","depends":{"ghost":"*"}}"#)),
            ("gamma.jar", fabric("{\"id\":\"gamma\",\"name\":\"Gamma\",\"version\":\"1.0\",\"description\":\"two\nlines\"}")),
            ("bundle.jar", jar(&[("fabric.mod.json", br#"{"id":"bundle","version":"1","jars":[{"file":"META-INF/jars/inner.jar"}]}"#), ("META-INF/jars/inner.jar", &inner)])),
            ("neo.jar", jar(&[("META-INF/neoforge.mods.toml", b"modLoader=\"javafml\"\n[[mods]]\nmodId=\"neo\"\ndisplayName=\"Neo\"\nversion=\"1\"\n")])),
            ("library.jar", jar(&[("a/B.class", b"x")])),
        ];
        for (name, bytes) in &files {
            fs::write(game.join("mods").join(name), bytes).unwrap();
        }
        fs::write(game.join("mods").join("broken.jar"), b"not a zip").unwrap();
        fs::write(game.join("mods").join("off.jar.disabled"), fabric(r#"{"id":"off","name":"Off","version":"3","provides":["ghost"]}"#)).unwrap();
        fs::write(game.join("logs").join("latest.log"), "\
[10:00:00] [main/INFO]: Loading Minecraft 1.21.1 with Fabric Loader 0.16.9
[10:00:01] [main/ERROR]: Incompatible mods found!
net.fabricmc.loader.impl.FormattedException: Some of your mods are incompatible with the game or each other!
More details:
\t - Mod 'Alpha' (alpha) 1.0 requires version 2.0 or later of mod 'Beta' (beta), but only the wrong version is present: 1.5!
\tat net.fabricmc.loader.impl.FormattedException.ofLocalized(FormattedException.java:51) ~[fabric-loader-0.16.9.jar:?]
").unwrap();

        let d = diagnose(&game, Lang::En).unwrap();
        let text: Vec<&str> = d.problems.iter().map(|f| f.text.as_str()).collect();
        let has = |needle: &str| text.iter().any(|t| t.contains(needle));
        assert_eq!((d.loader.as_str(), d.loader_version.as_str(), d.minecraft.as_str()), ("Fabric", "0.16.9", "1.21.1"));
        assert_eq!(d.mods, 7);
        assert!(has("broken.jar is damaged"), "{text:#?}");
        assert!(has("Alpha needs Beta 2.0+, but 1.5 is installed"), "{text:#?}");
        assert!(has("Alpha needs Fabric Loader 0.17+, but this game has 0.16.9"), "{text:#?}");
        assert!(has("Alpha does not work together with Gamma"), "{text:#?}");
        assert!(has("Alpha is installed 2 times (alpha-old.jar, alpha.jar)"), "{text:#?}");
        assert!(has("Beta needs Off, which is disabled (off.jar.disabled)"), "{text:#?}");
        assert!(has("Neo (neo.jar) is a NeoForge mod, but this game uses Fabric"), "{text:#?}");
        assert!(has("library.jar is not recognized"), "{text:#?}");
        assert!(!has("inner") && !has("minecraft"), "bundled and game dependencies are met: {text:#?}");
        let fixes = |needle: &str| d.problems.iter().find(|f| f.text.contains(needle)).map(|f| f.fixes.clone()).unwrap();
        let disable = |f: &str| Fix::Disable { file: f.into() };
        assert_eq!(fixes("installed 2 times"), [disable("alpha-old.jar")]);
        assert_eq!(fixes("Beta needs Off"), [Fix::Enable { file: "off.jar.disabled".into() }]);
        assert_eq!(fixes("broken.jar is damaged"), [disable("broken.jar")]);
        assert_eq!(fixes("Neo (neo.jar)"), [Fix::Update { file: "neo.jar".into() }, disable("neo.jar")]);
        assert_eq!(fixes("Alpha needs Beta 2.0+"), [Fix::Update { file: "beta.jar".into() }]);
        assert_eq!(fixes("does not work together"), [disable("alpha.jar"), disable("gamma.jar")]);
        let auto = |needle: &str| d.problems.iter().find(|f| f.text.contains(needle)).unwrap().auto;
        assert!(auto("installed 2 times") && auto("Beta needs Off") && !auto("does not work together") && !auto("Neo (neo.jar)"));

        let crash = d.crash.expect("crash");
        assert_eq!(crash.file, Path::new("logs").join("latest.log").display().to_string());
        assert!(crash.summary.contains("incompatible"), "{}", crash.summary);
        let suspects: Vec<(&str, Option<&str>)> = crash.suspects.iter().map(|s| (s.name.as_str(), s.file.as_deref())).collect();
        assert_eq!(suspects, [("Alpha", Some("alpha-old.jar")), ("Beta", Some("beta.jar"))]);
        assert!(crash.lines.iter().any(|x| x.contains("requires version 2.0")), "{:#?}", crash.lines);
        fs::remove_dir_all(&game).unwrap();
    }

    #[test]
    fn names() {
        let list = |n: usize| (1..=n).map(|i| format!("M{i}")).collect::<Vec<_>>();
        assert_eq!(name_list(&list(1), Lang::En), "M1");
        assert_eq!(name_list(&list(3), Lang::En), "M1, M2 and M3");
        assert_eq!(name_list(&list(9), Lang::Pt), "M1, M2 e mais 7");
    }

    #[test]
    fn setup_files() {
        let instance = std::env::temp_dir().join(format!("mrm-instance-{}", std::process::id()));
        let _ = fs::remove_dir_all(&instance);
        let game = instance.join(".minecraft");
        fs::create_dir_all(game.join("mods")).unwrap();
        fs::write(instance.join("mmc-pack.json"), r#"{"components":[{"uid":"net.minecraft","version":"1.21.1"},{"uid":"net.neoforged","version":"21.1.77"}]}"#).unwrap();
        // The instance folder leads to its .minecraft.
        let (found, mods) = locate(&instance).unwrap();
        assert_eq!((found.as_path(), mods.as_deref()), (game.as_path(), Some(game.join("mods").as_path())));
        assert_eq!(instance_info(&game), ("neoforge".into(), "21.1.77".into(), "1.21.1".into()));
        fs::write(game.join("modrinth.index.json"), r#"{"dependencies":{"fabric-loader":"0.16.9","minecraft":"1.21.4"}}"#).unwrap();
        let d = diagnose(&instance, Lang::En).unwrap();
        assert_eq!((d.loader.as_str(), d.loader_version.as_str(), d.minecraft.as_str()), ("Fabric", "0.16.9", "1.21.4"));
        assert!(!d.minecraft_guessed);
        fs::remove_dir_all(&instance).unwrap();
    }

    #[test]
    fn neoforge_report() {
        let names = Names {
            ids: HashMap::from([("zeta".into(), "Zeta".into()), ("jmi".into(), "JourneyMap Integration".into())]),
            jars: HashMap::from([("jmi-neoforge-1.21.1-1.6.jar".into(), "JourneyMap Integration".into())]),
            files: HashMap::new(),
        };
        let report = "\
---- Minecraft Crash Report ----
Description: Mod loading failures have occurred; consult the issue messages for more details

net.neoforged.neoforge.logging.CrashReportExtender$ModLoadingCrashException: Mod loading has failed

-- Mod loading issue for: jmi --
Details:
\tCaused by 0: com.google.gson.JsonSyntaxException: Expected BEGIN_OBJECT but was STRING
\t\tat TRANSFORMER/jmi@1.21.1-1.6/me.frankv.jmi.util.FileHelper.read(FileHelper.java:28) ~[jmi-neoforge-1.21.1-1.6.jar%23763!/:1.21.1-1.6] {re:classloading}
\t\tat TRANSFORMER/zeta@1.1-39/org.violetmoon.Zeta.fire(Zeta.java:1) ~[Zeta-1.1-39.jar#669!/:?] {}
\tFailure message: An uncaught parallel processing error has occurred.
\t\tjava.lang.RuntimeException: bad config
-- System Details --
\tMod List:
\t\tother.jar |Other |other |1.0
";
        let (summary, suspects, lines) = analyze(report, true, &names, Lang::Pt).unwrap();
        assert_eq!(summary, "O jogo não abriu: um mod falhou ao carregar.");
        assert_eq!(suspects, ["JourneyMap Integration", "Zeta"]);
        assert!(lines.iter().any(|x| x == "java.lang.RuntimeException: bad config"), "{lines:#?}");
        assert!(analyze("[10:00:00] [main/INFO]: all good", false, &names, Lang::En).is_none());
        let (java, _, _) = analyze("Exception in thread \"main\" java.lang.UnsupportedClassVersionError: x has been compiled by a more recent version of the Java Runtime (class file version 65.0)", false, &names, Lang::En).unwrap();
        assert!(java.contains("Java 21"), "{java}");
    }
}
