"use strict";
const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);

const TEXT = {
  en: {
    guide: "Guide", close: "Close", collection: "Collection ID or URL", load: "Load items", loading: "Loading...",
    filter: "Filter items", all: "All", none: "None", selected: "{n} of {total} selected", version: "Minecraft version",
    mods: "Mods, plugins and datapacks", resourcepacks: "Resource packs", shaders: "Shaders",
    dependencies: "Download required dependencies", stable: "Prefer stable releases", saveAs: "Save as", folder: "Folder",
    mrpackHint: "A .mrpack holds only references to the files, for launchers such as Prism. Fabric, Forge, NeoForge and Quilt only; plugins and datapacks are left out.",
    choose: "Choose folder", noFolder: "No folder selected", download: "Download", downloading: "Downloading...", cancel: "Cancel",
    check: "Check availability", checking: "Checking...",
    log: "Activity log", powered: "Powered by the Modrinth API.",
    done: "Download finished", cancelled: "Download cancelled",
    summary: "{ok} downloaded, {failed} failed, {incompatible} incompatible, {skipped} skipped",
    checkAll: "Everything is available", checkSome: "Not everything is available",
    checkSummary: "{ok} of {total} items have a version for Minecraft {mc} / {loader}.",
    notChecked: "{n} unselected items were not checked.",
    errCollection: "Enter the collection ID or URL.", errVersion: "Enter the Minecraft version.", errLoader: "Enter the loader.",
    errCategory: "Select at least one content type.", errItems: "Select at least one item.", errFolder: "Choose a destination folder.",
    viewDownload: "Download", viewDoctor: "Crash check", view: "View",
    gameFolder: "Game folder",
    gameHint: "The folder with the mods folder inside: a Prism or Modrinth App instance, or .minecraft. Choosing the mods folder also works. Nothing is changed or sent anywhere.",
    diagnose: "Check for problems", diagnosing: "Checking...", errGame: "Choose the game folder.",
    beforePlaying: "Before playing", noProblems: "No problems found in the mods.", error: "Error", warning: "Warning",
    lastCrash: "Last crash", noCrash: "No crash found in the logs.",
    oldCrash: "This crash is from before the last launch. The game may have started fine since.",
    suspects: "Likely cause: {names}", estimated: "estimated", modsCount: "{n} mods", copy: "Copy report", copied: "Copied",
    guideText: "1. Paste a public collection ID or URL.\n2. Optionally load the items and uncheck what you do not want.\n3. Pick the Minecraft version and loader. You can type values that are not listed.\n4. Choose the format and destination, then download.\n\nCheck availability tells you, without downloading, which items already have a version for the chosen Minecraft version and loader. Use it to see whether a pack can move to a newer version.\n\nRequired dependencies are downloaded even if you unchecked them. Existing files are never overwritten. Incompatible means no version exists for your Minecraft version and loader.\n\nCrash check reads a game folder (mods, logs and crash reports). Before you play, it tells you which mods are missing a dependency, are made for another loader or version, are installed twice or do not work together. If the game already crashed, it explains the last crash and names the likely mods. It only reads files on your computer.",
  },
  pt: {
    guide: "Guia", close: "Fechar", collection: "ID ou URL da coleção", load: "Carregar itens", loading: "Carregando...",
    filter: "Filtrar itens", all: "Todos", none: "Nenhum", selected: "{n} de {total} marcados", version: "Versão do Minecraft",
    mods: "Mods, plugins e datapacks", resourcepacks: "Resource packs", shaders: "Shaders",
    dependencies: "Baixar dependências obrigatórias", stable: "Preferir versões estáveis", saveAs: "Salvar como", folder: "Pasta",
    mrpackHint: "Um .mrpack guarda só as referências dos arquivos, para launchers como o Prism. Apenas Fabric, Forge, NeoForge e Quilt; plugins e datapacks ficam de fora.",
    choose: "Escolher pasta", noFolder: "Nenhuma pasta selecionada", download: "Baixar", downloading: "Baixando...", cancel: "Cancelar",
    check: "Verificar disponibilidade", checking: "Verificando...",
    log: "Registro de atividade", powered: "Usa a API do Modrinth.",
    done: "Download concluído", cancelled: "Download cancelado",
    summary: "{ok} baixados, {failed} falharam, {incompatible} incompatíveis, {skipped} ignorados",
    checkAll: "Tudo disponível", checkSome: "Nem tudo está disponível",
    checkSummary: "{ok} de {total} itens têm versão para Minecraft {mc} / {loader}.",
    notChecked: "{n} itens desmarcados não foram verificados.",
    errCollection: "Informe o ID ou a URL da coleção.", errVersion: "Informe a versão do Minecraft.", errLoader: "Informe o loader.",
    errCategory: "Marque ao menos um tipo de conteúdo.", errItems: "Marque ao menos um item.", errFolder: "Escolha uma pasta de destino.",
    viewDownload: "Baixar", viewDoctor: "Verificar crash", view: "Tela",
    gameFolder: "Pasta do jogo",
    gameHint: "A pasta que tem a pasta mods dentro: uma instância do Prism ou do Modrinth App, ou a .minecraft. Escolher a própria pasta mods também funciona. Nada é alterado nem enviado.",
    diagnose: "Procurar problemas", diagnosing: "Verificando...", errGame: "Escolha a pasta do jogo.",
    beforePlaying: "Antes de jogar", noProblems: "Nenhum problema encontrado nos mods.", error: "Erro", warning: "Aviso",
    lastCrash: "Último crash", noCrash: "Nenhum crash encontrado nos logs.",
    oldCrash: "Esse crash é de antes da última vez que o jogo abriu. Depois disso ele pode ter aberto normalmente.",
    suspects: "Provável causa: {names}", estimated: "estimado", modsCount: "{n} mods", copy: "Copiar relatório", copied: "Copiado",
    guideText: "1. Cole o ID ou a URL de uma coleção pública.\n2. Se quiser, carregue os itens e desmarque o que não quer.\n3. Escolha a versão do Minecraft e o loader. Dá para digitar valores fora da lista.\n4. Escolha o formato e o destino e baixe.\n\nVerificar disponibilidade mostra, sem baixar nada, quais itens já têm versão para o Minecraft e o loader escolhidos. Serve para saber se um pack já pode ir para uma versão mais nova.\n\nDependências obrigatórias são baixadas mesmo se desmarcadas. Nada é sobrescrito. Incompatível significa que não existe versão para o seu Minecraft e loader.\n\nVerificar crash lê a pasta do jogo (mods, logs e relatórios de crash). Antes de jogar, mostra quais mods estão sem dependência, são de outro loader ou versão, estão duplicados ou não funcionam juntos. Se o jogo já crashou, explica o último crash e aponta os mods prováveis. Só lê arquivos do seu computador.",
  },
};

// Popularity order; replaced by the live list when it loads.
let loaders = ["neoforge", "fabric", "forge", "quilt", "paper", "spigot", "purpur", "bukkit", "folia", "sponge", "velocity", "waterfall", "bungeecord", "datapack"];
// Modrinth's own platform colors.
const LOADER_COLORS = {
  fabric: "#dbb69b", quilt: "#c796f9", forge: "#959eef", neoforge: "#f99e6b", liteloader: "#7ab0ee",
  bukkit: "#f6af7b", bungeecord: "#d2c080", folia: "#a5e388", paper: "#ee8888", purpur: "#c3abf7",
  spigot: "#f1cc84", velocity: "#83d5ef", waterfall: "#78a4fb", sponge: "#f9e580", datapack: "#b4bac5",
};

const saved = JSON.parse(localStorage.getItem("settings") || "{}");
let lang = saved.lang === "pt" ? "pt" : "en";
let destination = saved.destination || "";
let game = saved.game || "";
let versions = [];
let items = []; // {id, name, kind, checked}
let busy = ""; // "", "download" or "check"

const t = (key, vars = {}) => TEXT[lang][key].replace(/\{(\w+)\}/g, (_, k) => vars[k]);
const el = (tag, props) => Object.assign(document.createElement(tag), props);
const category = (kind) => (kind === "shader" ? "shaders" : kind === "resourcepack" ? "resourcepacks" : "mods");
const mode = () => document.querySelector("[name=mode]:checked").value;

function save() {
  localStorage.setItem("settings", JSON.stringify({ lang, destination, game, version: $("version").value, loader: $("loader").value }));
}

function translate() {
  document.documentElement.lang = lang;
  for (const node of document.querySelectorAll("[data-t]")) node.textContent = t(node.dataset.t);
  for (const node of document.querySelectorAll("[data-p]")) {
    node.placeholder = t(node.dataset.p);
    node.setAttribute("aria-label", node.placeholder);
  }
  for (const node of document.querySelectorAll("[data-a]")) node.setAttribute("aria-label", t(node.dataset.a));
  $("lang").textContent = lang === "en" ? "PT" : "EN";
  $("destination").textContent = destination || t("noFolder");
  $("game").textContent = game || t("noFolder");
  setBusy(busy);
  count();
}

function showError(message, id = "error") {
  $(id).textContent = message;
  $(id).hidden = !message;
}

// Combobox: the input holds the value (anything can be typed), the list only suggests.
function combobox(input, options, colors = {}) {
  const list = $(input.getAttribute("aria-controls"));
  let shown = [];
  let active = -1;
  const isOpen = () => input.getAttribute("aria-expanded") === "true";

  function highlight(index) {
    active = index;
    [...list.children].forEach((li, i) => li.setAttribute("aria-selected", i === index));
    const li = list.children[index];
    if (!li) return input.removeAttribute("aria-activedescendant");
    input.setAttribute("aria-activedescendant", li.id);
    if (li.offsetTop < list.scrollTop) list.scrollTop = li.offsetTop - 4;
    else if (li.offsetTop + li.offsetHeight > list.scrollTop + list.clientHeight) list.scrollTop = li.offsetTop + li.offsetHeight - list.clientHeight + 4;
  }
  function open(query) {
    const q = query.trim().toLowerCase();
    shown = options().filter((o) => o.toLowerCase().includes(q));
    list.replaceChildren(...shown.map((value, i) => {
      const li = el("li", { id: `${list.id}-${i}`, textContent: value });
      li.setAttribute("role", "option");
      li.classList.toggle("current", value === input.value);
      if (colors[value]) {
        const dot = el("span", { className: "dot" });
        dot.style.setProperty("--c", colors[value]);
        li.prepend(dot);
      }
      li.onmousedown = (event) => { event.preventDefault(); choose(value); };
      return li;
    }));
    // Open upwards when the window has no room below.
    const box = input.getBoundingClientRect();
    list.classList.toggle("up", innerHeight - box.bottom < 260 && box.top > innerHeight - box.bottom);
    list.hidden = !shown.length;
    input.setAttribute("aria-expanded", shown.length > 0);
    highlight(shown.indexOf(input.value));
    const current = list.children[active];
    if (current) list.scrollTop = current.offsetTop - (list.clientHeight - current.offsetHeight) / 2;
  }
  function close() {
    list.hidden = true;
    input.setAttribute("aria-expanded", false);
    input.removeAttribute("aria-activedescendant");
  }
  function choose(value) {
    input.value = value;
    close();
    save();
  }

  list.onmousedown = (event) => event.preventDefault(); // keep focus in the input
  input.onclick = () => (isOpen() ? close() : open(""));
  input.oninput = () => open(input.value);
  input.onblur = close;
  input.onchange = save;
  input.onkeydown = (event) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (!isOpen()) return open("");
      const step = event.key === "ArrowDown" ? 1 : -1;
      highlight(active < 0 ? (step > 0 ? 0 : shown.length - 1) : (active + step + shown.length) % shown.length);
    } else if (event.key === "Enter" && isOpen()) {
      event.preventDefault();
      if (active >= 0) choose(shown[active]);
      else close();
    } else if (event.key === "Escape" && isOpen()) {
      event.preventDefault();
      close();
    }
  };
}

function count() {
  $("count").textContent = t("selected", { n: items.filter((i) => i.checked).length, total: items.length });
}

function renderItems() {
  const query = $("filter").value.toLowerCase();
  $("items").replaceChildren(...items
    .filter((i) => i.name.toLowerCase().includes(query))
    .map((item) => {
      const box = el("input", { type: "checkbox", checked: item.checked });
      box.onchange = () => { item.checked = box.checked; count(); };
      const label = el("label");
      const kind = item.kind === "resourcepack" ? "resource pack" : item.kind;
      label.append(box, el("span", { textContent: item.name }), el("small", { textContent: kind }));
      const row = el("li");
      row.append(label);
      return row;
    }));
  $("picker").hidden = !items.length;
  count();
}

function setChecked(value, only = () => true) {
  for (const item of items.filter(only)) item.checked = value;
  renderItems();
}

$("load").onclick = async () => {
  const collection = $("collection").value.trim();
  if (!collection) return showError(t("errCollection"));
  showError("");
  $("load").disabled = true;
  $("load").textContent = t("loading");
  try {
    const found = await invoke("items", { collection, lang });
    if (collection === $("collection").value.trim()) {
      items = found.map((i) => ({ ...i, checked: $(category(i.kind)).checked }))
        .sort((a, b) => a.kind.localeCompare(b.kind) || a.name.localeCompare(b.name));
      renderItems();
    }
  } catch (error) {
    showError(String(error));
  }
  $("load").disabled = false;
  $("load").textContent = t("load");
};

$("collection").onkeydown = (event) => { if (event.key === "Enter") $("load").click(); };
// A loaded list belongs to one collection: drop it when the field changes.
$("collection").oninput = () => { if (items.length) { items = []; renderItems(); } };
$("filter").oninput = renderItems;
$("all").onclick = () => setChecked(true);
$("none").onclick = () => setChecked(false);
for (const id of ["mods", "resourcepacks", "shaders"]) {
  $(id).onchange = () => setChecked($(id).checked, (i) => category(i.kind) === id);
}
for (const radio of document.querySelectorAll("[name=mode]")) {
  radio.onchange = () => { $("mrpack-hint").hidden = mode() !== "mrpack"; };
}

$("choose").onclick = async () => {
  const folder = await invoke("pick_folder");
  if (folder) { destination = folder; save(); translate(); }
};
$("lang").onclick = () => {
  lang = lang === "en" ? "pt" : "en";
  save();
  translate();
  if (!$("diagnosis").hidden) diagnose(); // the findings come in the chosen language
};
$("guide-open").onclick = () => $("guide").showModal();
$("cancel").onclick = () => { $("cancel").disabled = true; invoke("cancel"); };

function setBusy(kind) {
  busy = kind;
  $("inputs").disabled = Boolean(kind);
  $("start").disabled = Boolean(kind);
  $("check").disabled = Boolean(kind);
  $("start").textContent = t(kind === "download" ? "downloading" : "download");
  $("check").textContent = t(kind === "check" ? "checking" : "check");
  $("check").hidden = kind === "download";
  $("cancel").hidden = kind !== "download";
  $("cancel").disabled = false;
  $("progress").hidden = kind !== "download";
}

function options() {
  return {
    collection: $("collection").value.trim(),
    mcVersion: $("version").value.trim(),
    loader: $("loader").value.trim().toLowerCase(),
    includeMods: $("mods").checked,
    includeResourcepacks: $("resourcepacks").checked,
    includeShaders: $("shaders").checked,
    dependencies: $("dependencies").checked,
    preferStable: $("stable").checked,
    saveMode: mode(),
    destination,
    excluded: items.filter((i) => !i.checked).map((i) => i.id),
    lang,
  };
}

function problem(o, needsFolder) {
  return !o.collection ? "errCollection"
    : !o.mcVersion ? "errVersion"
    : !o.loader ? "errLoader"
    : !(o.includeMods || o.includeResourcepacks || o.includeShaders) ? "errCategory"
    : items.length && !items.some((i) => i.checked) ? "errItems"
    : needsFolder && !destination ? "errFolder" : "";
}

const row = (className, textContent) => el("li", { className, textContent });

function showResult(title, summary, output, rows) {
  $("result-title").textContent = title;
  $("summary").textContent = summary;
  $("output").textContent = output;
  $("output").hidden = !output;
  $("problems").replaceChildren(...rows);
  $("result").hidden = false;
  $("result").scrollIntoView({ block: "nearest" });
}

function showDownload(report) {
  showResult(
    t(report.cancelled ? "cancelled" : "done"),
    t("summary", { ok: report.success.length, failed: report.failed.length, incompatible: report.incompatible.length, skipped: report.skipped.length }),
    report.outputPath,
    [...report.failed.map((p) => row("fail", `${p.name}: ${p.reason}`)), ...report.incompatible.map((p) => row("warn", `${p.name}: ${p.reason}`))],
  );
}

function showCheck(report, o) {
  const missing = report.incompatible.length + report.failed.length;
  let summary = t("checkSummary", { ok: report.success.length, total: report.success.length + missing, mc: o.mcVersion, loader: o.loader });
  if (report.skipped.length) summary += " " + t("notChecked", { n: report.skipped.length });
  showResult(
    t(missing ? "checkSome" : "checkAll"),
    summary,
    "",
    [...report.incompatible.map((p) => row("warn", p.name)), ...report.failed.map((p) => row("fail", `${p.name}: ${p.reason}`))],
  );
}

async function start(kind) {
  const o = options();
  const key = problem(o, kind === "download");
  showError(key && t(key));
  if (key) return;
  save();
  $("result").hidden = true;
  if (kind === "download") {
    $("log").replaceChildren();
    $("progress").value = 0;
  }
  setBusy(kind);
  try {
    const report = await invoke(kind, { options: o });
    if (kind === "download") showDownload(report);
    else showCheck(report, o);
  } catch (error) {
    showError(String(error));
  }
  setBusy("");
}
$("start").onclick = () => start("download");
$("check").onclick = () => start("check");

// Crash check
for (const radio of document.querySelectorAll("[name=view]")) {
  radio.onchange = () => {
    $("download-view").hidden = radio.value !== "download";
    $("doctor-view").hidden = radio.value !== "doctor";
  };
}
$("game-choose").onclick = async () => {
  const folder = await invoke("pick_folder");
  if (folder) { game = folder; save(); translate(); }
};

function finding(level, text) {
  const li = el("li", { className: level === "error" ? "fail" : "warn" });
  li.append(el("strong", { textContent: `${t(level === "error" ? "error" : "warning")}: ` }), text);
  return li;
}

function showDiagnosis(d) {
  const minecraft = d.minecraft && `Minecraft ${d.minecraft}${d.minecraftGuessed ? ` (${t("estimated")})` : ""}`;
  $("game-info").textContent = [`${d.loader} ${d.loaderVersion}`.trim(), minecraft, t("modsCount", { n: d.mods })].filter(Boolean).join(" · ");
  $("findings").replaceChildren(...(d.problems.length ? d.problems.map((f) => finding(f.level, f.text)) : [row("ok", t("noProblems"))]));
  const c = d.crash;
  $("crash-summary").textContent = c ? c.summary : t("noCrash");
  $("crash-file").textContent = c ? `${c.file} · ${new Date(c.modified).toLocaleString(lang === "pt" ? "pt-BR" : "en-US")}` : "";
  $("crash-suspects").textContent = c && c.suspects.length ? t("suspects", { names: c.suspects.join(", ") }) : "";
  $("crash-lines").replaceChildren(...(c ? c.lines : []).map((line) => el("li", { textContent: line })));
  $("crash-file").hidden = !c;
  $("crash-old").hidden = !(c && c.old);
  $("crash-suspects").hidden = !(c && c.suspects.length);
  $("crash-lines").hidden = !(c && c.lines.length);
  $("diagnosis").hidden = false;
  $("diagnosis").scrollIntoView({ block: "nearest" });
}

async function diagnose() {
  if (!game) return showError(t("errGame"), "doctor-error");
  showError("", "doctor-error");
  $("diagnose").disabled = $("game-choose").disabled = true;
  $("diagnose").textContent = t("diagnosing");
  try {
    showDiagnosis(await invoke("diagnose", { folder: game, lang }));
  } catch (error) {
    $("diagnosis").hidden = true;
    showError(String(error), "doctor-error");
  }
  $("diagnose").disabled = $("game-choose").disabled = false;
  $("diagnose").textContent = t("diagnose");
}
$("diagnose").onclick = diagnose;

$("copy").onclick = async () => {
  await navigator.clipboard.writeText($("report").innerText);
  $("copy").textContent = t("copied");
  setTimeout(() => { $("copy").textContent = t("copy"); }, 1500);
};

window.__TAURI__.event.listen("progress", ({ payload }) => {
  if (payload.type === "progress") {
    $("progress").value = payload.done / Math.max(payload.total, 1);
  } else {
    $("log").append(el("li", { className: payload.level, textContent: payload.message }));
    $("log").scrollTop = $("log").scrollHeight;
  }
});

combobox($("version"), () => versions);
combobox($("loader"), () => loaders, LOADER_COLORS);
$("version").value = saved.version || "";
$("loader").value = saved.loader || "fabric";
translate();
invoke("tags").then(([liveVersions, liveLoaders]) => {
  versions = liveVersions;
  if (liveLoaders.length) loaders = liveLoaders;
  if (!$("version").value && versions.length) $("version").value = versions[0];
});
