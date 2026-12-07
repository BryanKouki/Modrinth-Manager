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
    log: "Activity log", powered: "Powered by the Modrinth API.",
    done: "Download finished", cancelled: "Download cancelled",
    summary: "{ok} downloaded, {failed} failed, {incompatible} incompatible, {skipped} skipped",
    errCollection: "Enter the collection ID or URL.", errVersion: "Enter the Minecraft version.", errLoader: "Enter the loader.",
    errCategory: "Select at least one content type.", errItems: "Select at least one item.", errFolder: "Choose a destination folder.",
    guideText: "1. Paste a public collection ID or URL.\n2. Optionally load the items and uncheck what you do not want.\n3. Pick the Minecraft version and loader. You can type values that are not listed.\n4. Choose the format and destination, then download.\n\nRequired dependencies are downloaded even if you unchecked them. Existing files are never overwritten. Incompatible means no version exists for your Minecraft version and loader.",
  },
  pt: {
    guide: "Guia", close: "Fechar", collection: "ID ou URL da coleção", load: "Carregar itens", loading: "Carregando...",
    filter: "Filtrar itens", all: "Todos", none: "Nenhum", selected: "{n} de {total} marcados", version: "Versão do Minecraft",
    mods: "Mods, plugins e datapacks", resourcepacks: "Resource packs", shaders: "Shaders",
    dependencies: "Baixar dependências obrigatórias", stable: "Preferir versões estáveis", saveAs: "Salvar como", folder: "Pasta",
    mrpackHint: "Um .mrpack guarda só as referências dos arquivos, para launchers como o Prism. Apenas Fabric, Forge, NeoForge e Quilt; plugins e datapacks ficam de fora.",
    choose: "Escolher pasta", noFolder: "Nenhuma pasta selecionada", download: "Baixar", downloading: "Baixando...", cancel: "Cancelar",
    log: "Registro de atividade", powered: "Usa a API do Modrinth.",
    done: "Download concluído", cancelled: "Download cancelado",
    summary: "{ok} baixados, {failed} falharam, {incompatible} incompatíveis, {skipped} ignorados",
    errCollection: "Informe o ID ou a URL da coleção.", errVersion: "Informe a versão do Minecraft.", errLoader: "Informe o loader.",
    errCategory: "Marque ao menos um tipo de conteúdo.", errItems: "Marque ao menos um item.", errFolder: "Escolha uma pasta de destino.",
    guideText: "1. Cole o ID ou a URL de uma coleção pública.\n2. Se quiser, carregue os itens e desmarque o que não quer.\n3. Escolha a versão do Minecraft e o loader. Dá para digitar valores fora da lista.\n4. Escolha o formato e o destino e baixe.\n\nDependências obrigatórias são baixadas mesmo se desmarcadas. Nada é sobrescrito. Incompatível significa que não existe versão para o seu Minecraft e loader.",
  },
};

const saved = JSON.parse(localStorage.getItem("settings") || "{}");
let lang = saved.lang === "pt" ? "pt" : "en";
let destination = saved.destination || "";
let items = []; // {id, name, kind, checked}
let running = false;

const t = (key, vars = {}) => TEXT[lang][key].replace(/\{(\w+)\}/g, (_, k) => vars[k]);
const el = (tag, props) => Object.assign(document.createElement(tag), props);
const category = (kind) => (kind === "shader" ? "shaders" : kind === "resourcepack" ? "resourcepacks" : "mods");
const mode = () => document.querySelector("[name=mode]:checked").value;

function save() {
  localStorage.setItem("settings", JSON.stringify({ lang, destination, version: $("version").value, loader: $("loader").value }));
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
  if (running) $("start").textContent = t("downloading");
  count();
}

function showError(message) {
  $("error").textContent = message;
  $("error").hidden = !message;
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
      label.append(box, el("span", { textContent: item.name }), el("small", { textContent: item.kind }));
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
// A datalist filters by the current value, so clear it on focus to show every option.
for (const id of ["version", "loader"]) {
  let previous = "";
  $(id).onfocus = () => { previous = $(id).value; $(id).value = ""; };
  $(id).onblur = () => { if (!$(id).value.trim()) $(id).value = previous; save(); };
}

$("choose").onclick = async () => {
  const folder = await invoke("pick_folder");
  if (folder) { destination = folder; save(); translate(); }
};
$("lang").onclick = () => { lang = lang === "en" ? "pt" : "en"; save(); translate(); };
$("guide-open").onclick = () => $("guide").showModal();
$("cancel").onclick = () => { $("cancel").disabled = true; invoke("cancel"); };

function setRunning(value) {
  running = value;
  $("inputs").disabled = value;
  $("start").disabled = value;
  $("start").textContent = t(value ? "downloading" : "download");
  $("cancel").hidden = !value;
  $("cancel").disabled = false;
  $("progress").hidden = !value;
}

function showResult(report) {
  $("result-title").textContent = t(report.cancelled ? "cancelled" : "done");
  $("summary").textContent = t("summary", {
    ok: report.success.length, failed: report.failed.length,
    incompatible: report.incompatible.length, skipped: report.skipped.length,
  });
  $("output").textContent = report.outputPath;
  const row = (kind) => (p) => el("li", { className: kind, textContent: `${p.name}: ${p.reason}` });
  $("problems").replaceChildren(...report.failed.map(row("fail")), ...report.incompatible.map(row("warn")));
  $("result").hidden = false;
  $("result").scrollIntoView({ block: "nearest" });
}

$("form").onsubmit = async (event) => {
  event.preventDefault();
  const options = {
    collection: $("collection").value.trim(),
    mcVersion: $("version").value.trim(),
    loader: $("loader").value.trim(),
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
  const problem = !options.collection ? "errCollection"
    : !options.mcVersion ? "errVersion"
    : !options.loader ? "errLoader"
    : !(options.includeMods || options.includeResourcepacks || options.includeShaders) ? "errCategory"
    : items.length && !items.some((i) => i.checked) ? "errItems"
    : !destination ? "errFolder" : "";
  showError(problem && t(problem));
  if (problem) return;

  save();
  $("log").replaceChildren();
  $("result").hidden = true;
  $("progress").value = 0;
  setRunning(true);
  try {
    const report = await invoke("download", { options });
    // Items excluded by hand come back as ids; show their names.
    report.skipped = report.skipped.map((s) => items.find((i) => i.id === s)?.name ?? s);
    showResult(report);
  } catch (error) {
    showError(String(error));
  }
  setRunning(false);
};

window.__TAURI__.event.listen("progress", ({ payload }) => {
  if (payload.type === "progress") {
    $("progress").value = payload.done / Math.max(payload.total, 1);
  } else {
    $("log").append(el("li", { className: payload.level, textContent: payload.message }));
    $("log").scrollTop = $("log").scrollHeight;
  }
});

function fill(id, values) {
  $(id).replaceChildren(...values.map((value) => el("option", { value })));
}

$("version").value = saved.version || "";
$("loader").value = saved.loader || "fabric";
fill("loaders", ["neoforge", "fabric", "forge", "quilt", "paper", "spigot", "purpur", "bukkit", "folia", "sponge", "velocity", "waterfall", "bungeecord", "datapack"]);
translate();
invoke("tags").then(([versions, loaders]) => {
  if (versions.length) fill("versions", versions);
  if (loaders.length) fill("loaders", loaders);
});
