"use strict";
const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);
const el = (tag, props = {}, ...children) => {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
};

const TEXT = {
  en: {
    guide: "Guide", close: "Close", sections: "Sections", tabPacks: "Modpacks", tabGame: "Fix my game", tabCollection: "Collections",
    powered: "Powered by the Modrinth API. Formerly Modrinth Collection Downloader.", log: "Activity log",
    choose: "Choose folder", noFolder: "No folder selected", cancel: "Cancel", loader: "Loader", openFolder: "Open folder",
    // Modpacks
    searchPacks: "Search modpacks", anyVersion: "Any version", anyLoader: "Any loader", search: "Search", fromFile: "From file",
    searching: "Searching...", popular: "Most downloaded modpacks", found: "{n} modpacks found", noResults: "No modpacks found.",
    pickPack: "Pick a modpack", pickPackHint: "Search on the left and pick a modpack, or install a .mrpack file you already have.\n\nInstalled into Prism's instances folder, the pack becomes a new Prism instance, ready to play. Anywhere else it becomes a ready-to-use game folder.",
    by: "by {author}", downloads: "{n} downloads", localFile: "Local .mrpack file", packVersion: "Version", loadingVersions: "Loading versions...",
    installInto: "Install into", destPrism: "This is Prism's instances folder: the pack becomes a new Prism instance.",
    destPlain: "A new folder named after the pack is created here. Nothing is overwritten.",
    install: "Install", installing: "Installing...", errPackDest: "Choose where to install.", errPackVersion: "Pick a version.",
    installed: "Modpack installed", installCancelled: "Install cancelled",
    installSummary: "{ok} files downloaded, {failed} failed, {skipped} server-only files left out.", needs: "Needs {what}.",
    checkGame: "Check this game", beta: "beta", alpha: "alpha",
    // Fix my game
    gamePick: "Game", otherFolder: "Other folder", mc: "Minecraft", diagnose: "Check", diagnosing: "Checking...",
    gameHint: "Pick a Prism instance or any game folder (the one with the mods folder). Checking only reads files: nothing changes until you click a fix.",
    noInstances: "No Prism instances found", chooseGame: "Choose a game", errGame: "Choose a game first.",
    beforePlaying: "Before playing", noProblems: "No problems found in the mods.", error: "Error", warning: "Warning",
    lastCrash: "Last crash", noCrash: "No crash found in the logs.", likely: "Likely cause",
    oldCrash: "This crash is from before the last launch. The game may have started fine since.",
    suspects: "Likely cause: {names}", estimated: "estimated", modsCount: "{n} mods", copy: "Copy report", copied: "Copied",
    fixAll: "Fix all ({n})", fixing: "Fixing...", pickOne: "Pick one:", fixed: "Done: {what}",
    fix_disable: "Disable {file}", fix_enable: "Enable {file}", fix_update: "Update {file}", fix_install: "Install {id}",
    // Collections
    collectionId: "Collection ID or URL", load: "Load items", loading: "Loading...", filter: "Filter items", all: "All", none: "None",
    selected: "{n} of {total} selected", mcVersion: "Minecraft version",
    mods: "Mods, plugins and datapacks", resourcepacks: "Resource packs", shaders: "Shaders",
    dependencies: "Download required dependencies", stable: "Prefer stable releases", saveAs: "Save as", folder: "Folder",
    mrpackHint: "A .mrpack holds only references to the files, for launchers such as Prism. Fabric, Forge, NeoForge and Quilt only; plugins and datapacks are left out.",
    download: "Download", downloading: "Downloading...", check: "Check availability", checking: "Checking...",
    best: "Find newest version", searching: "Searching...",
    channel: "Item versions", anyChannel: "Any: release, beta or alpha", betaChannel: "Release or beta", releaseChannel: "Release only", allowMissing: "Allow missing",
    bestAll: "Newest version with every item: {mc}", bestSome: "Newest version with at most {n} missing: {mc}", bestNone: "No Minecraft version fits",
    bestCount: "{ok} of {total} items have a version for {loader} there.", bestEvery: "With every item: {mc}.", bestNoEvery: "No version has every item.", bestRaise: "None of the selected items has a version for this loader.",
    bestFewest: "Newest version with the fewest missing: {mc} ({n} missing)", bestAbove: "Newer than that, the fewest missing is {mc}: {n} missing.", bestLeast: "The fewest missing is {mc}: {n} missing.", fewestTag: "fewest missing",
    bestNote: "Minecraft releases, newest first. Click a version to use it.", bestRow: "{ok} of {total}", bestMissing: "{n} missing", useVersion: "Use Minecraft {mc}",
    collectionHint: "Download every item of a public Modrinth collection into sorted folders, a .zip or a .mrpack. Check availability tells you, without downloading, which items already have a version for a Minecraft version and loader. Find newest version tells you the newest Minecraft version the whole collection runs on.",
    done: "Download finished", cancelled: "Download cancelled",
    summary: "{ok} downloaded, {failed} failed, {incompatible} incompatible, {skipped} skipped",
    checkAll: "Everything is available", checkSome: "Not everything is available",
    checkSummary: "{ok} of {total} items have a version for Minecraft {mc} / {loader}.", notChecked: "{n} unselected items were not checked.",
    errCollection: "Enter the collection ID or URL.", errVersion: "Enter the Minecraft version.", errLoader: "Enter the loader.",
    errCategory: "Select at least one content type.", errItems: "Select at least one item.", errFolder: "Choose a destination folder.",
    guideText: "Collections\nDownload every item of a public Modrinth collection into folders, a .zip or a .mrpack. Check availability tells you, without downloading, which items have a version for a Minecraft version and loader. Find newest version lists, for the loader, the newest Minecraft version every selected item has a version for, and how many items each newer version is still missing. Count only release (or beta) versions of the items, or allow a few missing items to see how far you can go. The newest version with the fewest missing items is marked in the list. Required dependencies are downloaded even if you unchecked them. Existing files are never overwritten.\n\nFix my game\nPick a Prism instance or a game folder and click Check. Before you play, it lists what will stop the game from starting: missing or disabled dependencies, wrong versions, mods for another loader or Minecraft, duplicates, mods that do not work together and damaged jars. Each problem has fix buttons: install the missing mod from Modrinth, update a mod to the version for this game, or turn a jar off or on the way Prism does. Fix all applies the fixes that need no choice. Updated jars are moved to mods-backup, never deleted.\nIf the game already crashed, it explains the last crash and names the likely mods.\n\nModpacks\nSearch Modrinth, pick a modpack and a version, choose where to install, and install. Every file is checked against Modrinth's checksum. Installed into Prism's instances folder (usually %APPDATA%\\PrismLauncher\\instances) the pack becomes a Prism instance; restart Prism if it does not show up. Anywhere else it becomes a game folder; the result tells you which Minecraft and loader version it needs.",
  },
  pt: {
    guide: "Guia", close: "Fechar", sections: "Seções", tabPacks: "Modpacks", tabGame: "Consertar jogo", tabCollection: "Coleções",
    powered: "Usa a API do Modrinth. Antigo Modrinth Collection Downloader.", log: "Registro de atividade",
    choose: "Escolher pasta", noFolder: "Nenhuma pasta selecionada", cancel: "Cancelar", loader: "Loader", openFolder: "Abrir pasta",
    searchPacks: "Buscar modpacks", anyVersion: "Qualquer versão", anyLoader: "Qualquer loader", search: "Buscar", fromFile: "De arquivo",
    searching: "Buscando...", popular: "Modpacks mais baixados", found: "{n} modpacks encontrados", noResults: "Nenhum modpack encontrado.",
    pickPack: "Escolha um modpack", pickPackHint: "Busque à esquerda e escolha um modpack, ou instale um arquivo .mrpack que você já tem.\n\nInstalado na pasta de instâncias do Prism, o pack vira uma nova instância do Prism, pronta para jogar. Em qualquer outro lugar vira uma pasta de jogo pronta para usar.",
    by: "por {author}", downloads: "{n} downloads", localFile: "Arquivo .mrpack local", packVersion: "Versão", loadingVersions: "Carregando versões...",
    installInto: "Instalar em", destPrism: "Esta é a pasta de instâncias do Prism: o pack vira uma nova instância do Prism.",
    destPlain: "Uma pasta nova com o nome do pack é criada aqui. Nada é sobrescrito.",
    install: "Instalar", installing: "Instalando...", errPackDest: "Escolha onde instalar.", errPackVersion: "Escolha uma versão.",
    installed: "Modpack instalado", installCancelled: "Instalação cancelada",
    installSummary: "{ok} arquivos baixados, {failed} falharam, {skipped} arquivos só de servidor ficaram de fora.", needs: "Precisa de {what}.",
    checkGame: "Verificar este jogo", beta: "beta", alpha: "alfa",
    gamePick: "Jogo", otherFolder: "Outra pasta", mc: "Minecraft", diagnose: "Verificar", diagnosing: "Verificando...",
    gameHint: "Escolha uma instância do Prism ou qualquer pasta de jogo (a que tem a pasta mods). Verificar só lê os arquivos: nada muda até você clicar numa correção.",
    noInstances: "Nenhuma instância do Prism encontrada", chooseGame: "Escolha um jogo", errGame: "Escolha um jogo primeiro.",
    beforePlaying: "Antes de jogar", noProblems: "Nenhum problema encontrado nos mods.", error: "Erro", warning: "Aviso",
    lastCrash: "Último crash", noCrash: "Nenhum crash encontrado nos logs.", likely: "Provável causa",
    oldCrash: "Esse crash é de antes da última vez que o jogo abriu. Depois disso ele pode ter aberto normalmente.",
    suspects: "Provável causa: {names}", estimated: "estimado", modsCount: "{n} mods", copy: "Copiar relatório", copied: "Copiado",
    fixAll: "Corrigir tudo ({n})", fixing: "Corrigindo...", pickOne: "Escolha um:", fixed: "Feito: {what}",
    fix_disable: "Desativar {file}", fix_enable: "Ativar {file}", fix_update: "Atualizar {file}", fix_install: "Instalar {id}",
    collectionId: "ID ou URL da coleção", load: "Carregar itens", loading: "Carregando...", filter: "Filtrar itens", all: "Todos", none: "Nenhum",
    selected: "{n} de {total} marcados", mcVersion: "Versão do Minecraft",
    mods: "Mods, plugins e datapacks", resourcepacks: "Resource packs", shaders: "Shaders",
    dependencies: "Baixar dependências obrigatórias", stable: "Preferir versões estáveis", saveAs: "Salvar como", folder: "Pasta",
    mrpackHint: "Um .mrpack guarda só as referências dos arquivos, para launchers como o Prism. Apenas Fabric, Forge, NeoForge e Quilt; plugins e datapacks ficam de fora.",
    download: "Baixar", downloading: "Baixando...", check: "Verificar disponibilidade", checking: "Verificando...",
    best: "Achar versão mais nova", searching: "Procurando...",
    channel: "Versões dos itens", anyChannel: "Qualquer: release, beta ou alfa", betaChannel: "Release ou beta", releaseChannel: "Só release", allowMissing: "Aceitar faltando",
    bestAll: "Versão mais nova com todos os itens: {mc}", bestSome: "Versão mais nova com no máximo {n} faltando: {mc}", bestNone: "Nenhuma versão do Minecraft serve",
    bestCount: "{ok} de {total} itens têm versão para {loader} nela.", bestEvery: "Com todos os itens: {mc}.", bestNoEvery: "Nenhuma versão tem todos os itens.", bestRaise: "Nenhum item marcado tem versão para este loader.",
    bestFewest: "Versão mais nova com menos faltando: {mc} ({n} faltando)", bestAbove: "Acima dela, a com menos faltando é {mc}: {n} faltando.", bestLeast: "A com menos faltando é {mc}: {n} faltando.", fewestTag: "menos faltando",
    bestNote: "Versões oficiais do Minecraft, da mais nova para a mais antiga. Clique numa versão para usá-la.", bestRow: "{ok} de {total}", bestMissing: "{n} faltando", useVersion: "Usar Minecraft {mc}",
    collectionHint: "Baixe todos os itens de uma coleção pública do Modrinth em pastas separadas, num .zip ou num .mrpack. Verificar disponibilidade mostra, sem baixar nada, quais itens já têm versão para um Minecraft e loader. Achar versão mais nova mostra o Minecraft mais novo em que a coleção inteira funciona.",
    done: "Download concluído", cancelled: "Download cancelado",
    summary: "{ok} baixados, {failed} falharam, {incompatible} incompatíveis, {skipped} ignorados",
    checkAll: "Tudo disponível", checkSome: "Nem tudo está disponível",
    checkSummary: "{ok} de {total} itens têm versão para Minecraft {mc} / {loader}.", notChecked: "{n} itens desmarcados não foram verificados.",
    errCollection: "Informe o ID ou a URL da coleção.", errVersion: "Informe a versão do Minecraft.", errLoader: "Informe o loader.",
    errCategory: "Marque ao menos um tipo de conteúdo.", errItems: "Marque ao menos um item.", errFolder: "Escolha uma pasta de destino.",
    guideText: "Coleções\nBaixe todos os itens de uma coleção pública do Modrinth em pastas, num .zip ou num .mrpack. Verificar disponibilidade mostra, sem baixar nada, quais itens têm versão para um Minecraft e loader. Achar versão mais nova mostra, para o loader, o Minecraft mais novo em que todos os itens marcados têm versão, e quantos itens ainda faltam em cada versão mais nova. Conte só versões release (ou beta) dos itens, ou aceite alguns itens faltando para ver até onde dá para ir. A versão mais nova com menos itens faltando fica marcada na lista. Dependências obrigatórias são baixadas mesmo se desmarcadas. Nada é sobrescrito.\n\nConsertar jogo\nEscolha uma instância do Prism ou uma pasta de jogo e clique em Verificar. Antes de jogar, mostra o que vai impedir o jogo de abrir: dependências faltando ou desativadas, versões erradas, mods de outro loader ou Minecraft, duplicados, mods que não funcionam juntos e jars danificados. Cada problema tem botões de correção: instalar o mod que falta pelo Modrinth, atualizar um mod para a versão deste jogo, ou desativar/ativar um jar do mesmo jeito que o Prism faz. Corrigir tudo aplica as correções que não pedem escolha. Jars atualizados vão para mods-backup, nunca são apagados.\nSe o jogo já crashou, explica o último crash e aponta os mods prováveis.\n\nModpacks\nBusque no Modrinth, escolha um modpack e uma versão, escolha onde instalar e instale. Cada arquivo é conferido com o checksum do Modrinth. Instalado na pasta de instâncias do Prism (normalmente %APPDATA%\\PrismLauncher\\instances), o pack vira uma instância do Prism; reinicie o Prism se ela não aparecer. Em outro lugar vira uma pasta de jogo; o resultado diz qual Minecraft e versão do loader ele precisa.",
  },
};

const LOADER_LABELS = { fabric: "Fabric", neoforge: "NeoForge", forge: "Forge", quilt: "Quilt" };
// Modrinth's own platform colors.
const LOADER_COLORS = {
  fabric: "#dbb69b", quilt: "#c796f9", forge: "#959eef", neoforge: "#f99e6b", liteloader: "#7ab0ee",
  bukkit: "#f6af7b", bungeecord: "#d2c080", folia: "#a5e388", paper: "#ee8888", purpur: "#c3abf7",
  spigot: "#f1cc84", velocity: "#83d5ef", waterfall: "#78a4fb", sponge: "#f9e580", datapack: "#b4bac5",
};

const saved = JSON.parse(localStorage.getItem("settings") || "{}");
let lang = saved.lang === "pt" ? "pt" : "en";
let tab = ["collection", "game", "packs"].includes(saved.tab) ? saved.tab : "collection";
let versions = []; // Minecraft releases, newest first
// Popularity order; replaced by the live list when it loads.
let loaders = ["neoforge", "fabric", "forge", "quilt", "paper", "spigot", "purpur", "bukkit", "folia", "sponge", "velocity", "waterfall", "bungeecord", "datapack"];
let busy = ""; // "", "pack", "download" or "check": one long job at a time
let activeJob = null; // the job box receiving progress events

// Modpacks
let hits = [];
let selected = null; // { hit } or { path }
let packVersions = [];
let packDest = saved.packDest || "";
let searchToken = 0;
// Fix my game
let gameFolder = saved.game || "";
let prismDir = saved.prismDir || "";
let diagnosis = null;
let gameChecked = false;
// Collections
let destination = saved.destination || "";
let items = []; // {id, name, kind, checked}
let coverage = null; // last "Find newest version" result, re-filtered without new requests

const t = (key, vars = {}) => TEXT[lang][key].replace(/\{(\w+)\}/g, (_, k) => vars[k]);
const compact = () => new Intl.NumberFormat(lang === "pt" ? "pt-BR" : "en-US", { notation: "compact" });

function save() {
  localStorage.setItem("settings", JSON.stringify({
    lang, tab, packDest, game: gameFolder, prismDir, destination,
    version: $("version").value, loader: $("loader").value, packMc: $("pack-mc").value, packLoader: $("pack-loader").value,
  }));
}

function showError(message, id) {
  $(id).textContent = message;
  $(id).hidden = !message;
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
  setBusy(busy);
  count();
  renderHits();
  if (selected) showPackDetail();
  loadInstances();
}

// -- tabs ---------------------------------------------------------------------

function showTab(name) {
  tab = name;
  for (const button of document.querySelectorAll("[role=tab]")) {
    const on = button.getAttribute("aria-controls") === name;
    button.setAttribute("aria-selected", on);
    button.tabIndex = on ? 0 : -1;
    $(button.getAttribute("aria-controls")).hidden = !on;
  }
  save();
  if (name === "game" && gameFolder && !gameChecked) diagnose(true);
  if (name === "packs" && !searchToken) searchPacks();
}

for (const button of document.querySelectorAll("[role=tab]")) {
  button.onclick = () => showTab(button.getAttribute("aria-controls"));
  button.onkeydown = (event) => {
    const all = [...document.querySelectorAll("[role=tab]")];
    const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (!step) return;
    const next = all[(all.indexOf(button) + step + all.length) % all.length];
    next.focus();
    next.click();
  };
}

// -- combobox: the input holds the value (anything can be typed), the list only suggests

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
    input.dispatchEvent(new Event("change"));
  }

  list.onmousedown = (event) => event.preventDefault(); // keep focus in the input
  input.onclick = () => (isOpen() ? close() : open(""));
  input.oninput = () => open(input.value);
  input.onblur = close;
  input.addEventListener("change", save);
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

// -- long jobs: progress, result and log --------------------------------------

function setBusy(kind) {
  busy = kind;
  $("pack-install").disabled = $("start").disabled = $("check").disabled = $("best").disabled = Boolean(kind);
  $("pack-install").textContent = t(kind === "pack" ? "installing" : "install");
  $("pack-cancel").hidden = kind !== "pack";
  $("start").textContent = t(kind === "download" ? "downloading" : "download");
  $("check").textContent = t(kind === "check" ? "checking" : "check");
  $("check").hidden = $("best").hidden = kind === "download";
  $("best").textContent = t(kind === "best" ? "searching" : "best");
  $("cancel").hidden = kind !== "download";
  $("cancel").disabled = $("pack-cancel").disabled = false;
  $("inputs").disabled = Boolean(kind) && kind !== "pack";
}

function startJob(id, progress = true) {
  const job = $(`${id}-job`);
  job.hidden = false;
  job.querySelector(".result").hidden = true;
  job.querySelector(".log").replaceChildren();
  job.querySelector("progress").value = 0;
  job.querySelector("progress").hidden = !progress;
  activeJob = job;
  return job;
}

function endJob(job, { title, summary = "", path = "", note = "", actions = [], rows = [] }) {
  job.querySelector("progress").hidden = true;
  const result = job.querySelector(".result");
  result.querySelector("h3").textContent = title;
  result.querySelector(".summary").textContent = summary;
  result.querySelector(".path").textContent = path;
  result.querySelector(".path").hidden = !path;
  result.querySelector(".note").textContent = note;
  result.querySelector(".note").hidden = !note;
  if (path) actions.unshift(button(t("openFolder"), () => invoke("open_folder", { path })));
  result.querySelector(".actions").replaceChildren(...actions);
  result.querySelector(".problems").replaceChildren(...rows);
  result.hidden = false;
  activeJob = null;
}

const button = (textContent, onclick, className = "") => el("button", { type: "button", textContent, onclick, className });
const row = (className, textContent) => el("li", { className, textContent });
const problemRows = (report) => [
  ...report.failed.map((p) => row("fail", `${p.name}: ${p.reason}`)),
  ...report.incompatible.map((p) => row("warn", `${p.name}: ${p.reason}`)),
];

window.__TAURI__.event.listen("progress", ({ payload }) => {
  if (!activeJob) return;
  if (payload.type === "progress") {
    activeJob.querySelector("progress").value = payload.done / Math.max(payload.total, 1);
  } else {
    const log = activeJob.querySelector(".log");
    log.append(el("li", { className: payload.level, textContent: payload.message }));
    log.scrollTop = log.scrollHeight;
  }
});

// -- Modpacks -----------------------------------------------------------------

const range = (list) => (list.length > 1 ? `${list[0]} – ${list[list.length - 1]}` : list[0] || "");

function loaderTag(name) {
  const dot = el("span", { className: "dot" });
  dot.style.setProperty("--c", LOADER_COLORS[name] || "#b4bac5");
  return el("span", {}, dot, LOADER_LABELS[name] || name);
}

function renderHits() {
  $("pack-results").replaceChildren(...hits.map((hit) => {
    const card = el("button", { type: "button", className: "card" });
    card.setAttribute("aria-pressed", selected?.hit?.id === hit.id);
    const meta = el("div", { className: "meta" },
      ...hit.categories.filter((c) => LOADER_LABELS[c]).map(loaderTag),
      el("span", { textContent: range(hit.versions) }),
      el("span", { textContent: t("downloads", { n: compact().format(hit.downloads) }) }));
    card.append(el("strong", { textContent: hit.title }), el("span", { className: "hint", textContent: t("by", { author: hit.author }) }),
      el("span", { className: "desc", textContent: hit.description }), meta);
    card.onclick = () => selectPack(hit);
    return el("li", {}, card);
  }));
}

async function searchPacks() {
  const token = ++searchToken;
  const query = $("pack-query").value.trim();
  $("pack-status").textContent = t("searching");
  try {
    const found = await invoke("search", { query, mc: $("pack-mc").value.trim(), loader: $("pack-loader").value, lang });
    if (token !== searchToken) return;
    hits = found;
    $("pack-status").textContent = !hits.length ? t("noResults") : query ? t("found", { n: hits.length }) : t("popular");
  } catch (error) {
    if (token !== searchToken) return;
    hits = [];
    $("pack-status").textContent = String(error);
  }
  renderHits();
}

$("pack-search").onsubmit = (event) => { event.preventDefault(); searchPacks(); };
$("pack-loader").onchange = () => { save(); searchPacks(); if (selected?.hit) renderVersions(); };
$("pack-mc").addEventListener("change", () => { searchPacks(); if (selected?.hit) renderVersions(); });

async function selectPack(hit) {
  selected = { hit };
  packVersions = [];
  renderHits();
  showPackDetail();
  try {
    const list = await invoke("versions", { project: hit.id, lang });
    if (selected?.hit !== hit) return;
    packVersions = list;
    renderVersions();
  } catch (error) {
    showError(String(error), "pack-error");
  }
}

function versionLabel(v) {
  const kind = v.version_type === "release" ? "" : ` · ${t(v.version_type) || v.version_type}`;
  return `${v.version_number} · Minecraft ${v.game_versions.join(", ")} · ${v.loaders.map((l) => LOADER_LABELS[l] || l).join(", ")}${kind}`;
}

function renderVersions() {
  const select = $("pack-version");
  if (!packVersions.length) {
    select.replaceChildren(el("option", { value: "", textContent: t("loadingVersions") }));
    select.disabled = true;
    return;
  }
  // Versions for the search filters first; all of them when none fits.
  const mc = $("pack-mc").value.trim();
  const loader = $("pack-loader").value;
  const fits = packVersions.filter((v) => (!mc || v.game_versions.includes(mc)) && (!loader || v.loaders.includes(loader)));
  const shown = fits.length ? fits : packVersions;
  const before = select.value;
  select.replaceChildren(...shown.map((v) => el("option", { value: v.id, textContent: versionLabel(v) })));
  select.value = shown.some((v) => v.id === before) ? before : (shown.find((v) => v.version_type === "release") || shown[0]).id;
  select.disabled = false;
}

function showPackDetail() {
  $("pack-empty").hidden = true;
  $("pack-detail").hidden = false;
  const hit = selected.hit;
  $("pack-title").textContent = hit ? hit.title : selected.path.split(/[\\/]/).pop();
  $("pack-meta").textContent = hit ? `${t("by", { author: hit.author })} · ${t("downloads", { n: compact().format(hit.downloads) })}` : t("localFile");
  $("pack-desc").textContent = hit ? hit.description : selected.path;
  $("pack-version-field").hidden = !hit;
  if (hit) renderVersions();
  showDest();
}

async function showDest() {
  $("pack-dest").textContent = packDest || t("noFolder");
  const prism = Boolean(packDest) && await invoke("is_prism", { dir: packDest });
  $("pack-dest-hint").textContent = packDest ? t(prism ? "destPrism" : "destPlain") : "";
  return prism;
}

$("pack-file").onclick = async () => {
  const path = await invoke("pick_pack");
  if (!path) return;
  selected = { path };
  renderHits();
  showPackDetail();
};

$("pack-dest-choose").onclick = async () => {
  const folder = await invoke("pick_folder");
  if (folder) { packDest = folder; save(); showDest(); }
};

$("pack-install").onclick = async () => {
  const source = selected.path || $("pack-version").value;
  const problem = !packDest ? "errPackDest" : !source ? "errPackVersion" : "";
  showError(problem && t(problem), "pack-error");
  if (problem) return;
  const prism = await showDest();
  const job = startJob("pack");
  setBusy("pack");
  try {
    const report = await invoke("install_pack", { source, destination: packDest, lang });
    const actions = [];
    if (report.outputPath) {
      if (prism) { prismDir = packDest; save(); }
      actions.push(button(t("checkGame"), () => { gameFolder = report.outputPath; save(); loadInstances(); showTab("game"); diagnose(true); }));
    }
    endJob(job, {
      title: t(report.cancelled ? "installCancelled" : "installed"),
      summary: t("installSummary", { ok: report.success.length, failed: report.failed.length, skipped: report.skipped.length }),
      path: report.outputPath,
      note: report.note && t("needs", { what: report.note }),
      actions,
      rows: problemRows(report),
    });
  } catch (error) {
    job.hidden = true;
    activeJob = null;
    showError(String(error), "pack-error");
  }
  setBusy("");
};
$("pack-cancel").onclick = () => { $("pack-cancel").disabled = true; invoke("cancel"); };

// -- Fix my game --------------------------------------------------------------

async function loadInstances() {
  if (!prismDir) prismDir = (await invoke("prism_home")) || "";
  const list = prismDir ? await invoke("instances", { dir: prismDir }) : [];
  const options = list.map((i) => el("option", { value: i.path, textContent: i.name }));
  if (gameFolder && !list.some((i) => i.path === gameFolder)) options.unshift(el("option", { value: gameFolder, textContent: gameFolder }));
  if (!gameFolder) options.unshift(el("option", { value: "", textContent: t(list.length ? "chooseGame" : "noInstances") }));
  $("game-instance").replaceChildren(...options);
  $("game-instance").value = gameFolder;
  $("game-path").textContent = gameFolder;
}

$("game-instance").onchange = () => {
  gameFolder = $("game-instance").value;
  save();
  $("game-path").textContent = gameFolder;
  if (gameFolder) diagnose(true);
};
$("game-choose").onclick = async () => {
  const folder = await invoke("pick_folder");
  if (!folder) return;
  gameFolder = folder;
  save();
  await loadInstances();
  diagnose(true);
};

function setGameBusy(on) {
  $("game-strip").inert = $("diagnosis").inert = on;
}

function status(message) {
  $("game-status").textContent = message;
  $("game-status").hidden = !message;
}

/// `fresh`: a newly chosen game, whose detected Minecraft and loader replace the fields.
async function diagnose(fresh = false) {
  if (!gameFolder) return showError(t("errGame"), "game-error");
  showError("", "game-error");
  if (fresh) status("");
  gameChecked = true;
  $("diagnose").textContent = t("diagnosing");
  setGameBusy(true);
  try {
    diagnosis = await invoke("diagnose", { folder: gameFolder, lang });
    if (fresh || !$("game-mc").value) $("game-mc").value = diagnosis.minecraft;
    if ((fresh || !$("game-loader").value) && LOADER_LABELS[diagnosis.loader.toLowerCase()]) $("game-loader").value = diagnosis.loader.toLowerCase();
    showDiagnosis(diagnosis);
  } catch (error) {
    diagnosis = null;
    $("diagnosis").hidden = true;
    showError(String(error), "game-error");
  }
  $("diagnose").textContent = t("diagnose");
  setGameBusy(false);
}
$("diagnose").onclick = () => diagnose();

const fixLabel = (fix) => t(`fix_${fix.action}`, { file: fix.file, id: fix.id });
const fixButton = (fix) => button(fixLabel(fix), () => applyFixes([fix]));

function findingRow(f) {
  const bad = f.level === "error";
  const li = el("li", { className: `finding ${bad ? "bad" : ""}` },
    el("div", {}, el("strong", { className: bad ? "fail" : "warn", textContent: `${t(bad ? "error" : "warning")}: ` }), f.text));
  if (f.fixes.length) {
    const fixes = el("div", { className: "fixes" });
    if (!f.auto && f.fixes.length > 1) fixes.append(el("span", { className: "choice", textContent: t("pickOne") }));
    fixes.append(...f.fixes.map(fixButton));
    li.append(fixes);
  }
  return li;
}

function showDiagnosis(d) {
  const minecraft = d.minecraft && `Minecraft ${d.minecraft}${d.minecraftGuessed ? ` (${t("estimated")})` : ""}`;
  $("game-info").textContent = [`${d.loader} ${d.loaderVersion}`.trim(), minecraft, t("modsCount", { n: d.mods })].filter(Boolean).join(" · ");
  $("findings").replaceChildren(...(d.problems.length ? d.problems.map(findingRow) : [el("li", { className: "finding ok", textContent: t("noProblems") })]));
  const auto = d.problems.filter((f) => f.auto && f.fixes.length);
  $("fix-all").hidden = !auto.length;
  $("fix-all").textContent = t("fixAll", { n: auto.length });
  // Several problems can share one fix: apply each once.
  $("fix-all").onclick = () => applyFixes([...new Map(auto.flatMap((f) => f.fixes).map((x) => [JSON.stringify(x), x])).values()]);

  const c = d.crash;
  $("crash-summary").textContent = c ? c.summary : t("noCrash");
  $("crash-file").textContent = c ? `${c.file} · ${new Date(c.modified).toLocaleString(lang === "pt" ? "pt-BR" : "en-US")}` : "";
  $("crash-file").hidden = !c;
  $("crash-old").hidden = !(c && c.old);
  const suspects = c ? c.suspects : [];
  $("crash-likely").hidden = !suspects.length;
  $("crash-suspects").replaceChildren(...suspects.map((s) => el("li", { className: "finding" }, el("div", { textContent: s.name }),
    ...(s.file ? [el("div", { className: "fixes" }, fixButton({ action: "update", file: s.file }), fixButton({ action: "disable", file: s.file }))] : []))));
  $("crash-lines").replaceChildren(...(c ? c.lines : []).map((line) => el("li", { textContent: line })));
  $("crash-lines").hidden = !(c && c.lines.length);
  $("diagnosis").hidden = false;
}

async function applyFixes(list) {
  setGameBusy(true);
  status(t("fixing"));
  const done = [];
  const failed = [];
  for (const fix of list) {
    try {
      const report = await invoke("fix", { folder: gameFolder, fix, mc: $("game-mc").value.trim(), loader: $("game-loader").value, lang });
      done.push(...report.success);
      failed.push(...[...report.failed, ...report.incompatible].map((p) => `${p.name}: ${p.reason}`));
    } catch (error) {
      failed.push(String(error));
    }
  }
  await diagnose();
  status(done.length ? t("fixed", { what: done.join(", ") }) : "");
  showError(failed.join("\n"), "game-error");
}

function reportText(d) {
  const lines = [$("game-info").textContent, "", `${t("beforePlaying")}:`];
  lines.push(...(d.problems.length ? d.problems.map((f) => `- [${t(f.level === "error" ? "error" : "warning")}] ${f.text}`) : [t("noProblems")]));
  lines.push("", `${t("lastCrash")}:`);
  const c = d.crash;
  if (!c) lines.push(t("noCrash"));
  else {
    lines.push(c.file, c.summary);
    if (c.suspects.length) lines.push(t("suspects", { names: c.suspects.map((s) => s.name).join(", ") }));
    lines.push(...c.lines.map((x) => `  ${x}`));
  }
  return lines.join("\n");
}

$("copy").onclick = async () => {
  if (!diagnosis) return;
  await navigator.clipboard.writeText(reportText(diagnosis));
  $("copy").textContent = t("copied");
  setTimeout(() => { $("copy").textContent = t("copy"); }, 1500);
};

// -- Collections --------------------------------------------------------------

const category = (kind) => (kind === "shader" ? "shaders" : kind === "resourcepack" ? "resourcepacks" : "mods");
const mode = () => document.querySelector("[name=mode]:checked").value;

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
      const kind = item.kind === "resourcepack" ? "resource pack" : item.kind;
      return el("li", {}, el("label", {}, box, el("span", { textContent: item.name }), el("small", { textContent: kind })));
    }));
  $("picker").hidden = !items.length;
  count();
}

function setChecked(value, only = () => true) {
  for (const item of items.filter(only)) item.checked = value;
  renderItems();
}

$("load").onclick = async () => {
  const collection = $("collection-id").value.trim();
  if (!collection) return showError(t("errCollection"), "error");
  showError("", "error");
  $("load").disabled = true;
  $("load").textContent = t("loading");
  try {
    const found = await invoke("items", { collection, lang });
    if (collection === $("collection-id").value.trim()) {
      items = found.map((i) => ({ ...i, checked: $(category(i.kind)).checked }))
        .sort((a, b) => a.kind.localeCompare(b.kind) || a.name.localeCompare(b.name));
      renderItems();
    }
  } catch (error) {
    showError(String(error), "error");
  }
  $("load").disabled = false;
  $("load").textContent = t("load");
};

$("collection-id").onkeydown = (event) => { if (event.key === "Enter") $("load").click(); };
// A loaded list belongs to one collection: drop it when the field changes.
$("collection-id").oninput = () => { if (items.length) { items = []; renderItems(); } };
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
  if (folder) { destination = folder; save(); $("destination").textContent = destination; }
};
$("cancel").onclick = () => { $("cancel").disabled = true; invoke("cancel"); };

function options() {
  return {
    collection: $("collection-id").value.trim(),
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

function problem(o, kind) {
  return !o.collection ? "errCollection"
    : !o.mcVersion && kind !== "best" ? "errVersion"
    : !o.loader ? "errLoader"
    : !(o.includeMods || o.includeResourcepacks || o.includeShaders) ? "errCategory"
    : items.length && !items.some((i) => i.checked) ? "errItems"
    : kind === "download" && !destination ? "errFolder" : "";
}

async function start(kind) {
  const o = options();
  const key = problem(o, kind);
  showError(key && t(key), "error");
  if (key) return;
  save();
  $("collection-empty").hidden = true;
  const job = startJob("collection", kind !== "check");
  coverage = null;
  $("best-filters").hidden = true;
  setBusy(kind);
  try {
    const report = await invoke(kind, { options: o });
    if (kind === "best") {
      coverage = { ...report, loader: o.loader };
      endJob(job, { title: "" });
      renderBest();
    } else if (kind === "download") {
      endJob(job, {
        title: t(report.cancelled ? "cancelled" : "done"),
        summary: t("summary", { ok: report.success.length, failed: report.failed.length, incompatible: report.incompatible.length, skipped: report.skipped.length }),
        path: report.outputPath,
        rows: problemRows(report),
      });
    } else {
      const missing = report.incompatible.length + report.failed.length;
      let summary = t("checkSummary", { ok: report.success.length, total: report.success.length + missing, mc: o.mcVersion, loader: o.loader });
      if (report.skipped.length) summary += " " + t("notChecked", { n: report.skipped.length });
      endJob(job, {
        title: t(missing ? "checkSome" : "checkAll"),
        summary,
        rows: [...report.incompatible.map((p) => row("warn", p.name)), ...report.failed.map((p) => row("fail", `${p.name}: ${p.reason}`))],
      });
    }
  } catch (error) {
    job.hidden = true;
    activeJob = null;
    showError(String(error), "error");
  }
  setBusy("");
}
$("start").onclick = () => start("download");
$("check").onclick = () => start("check");
$("best").onclick = () => start("best");

// Which game versions the collection runs on, for the chosen channel and number of missing items.
function bestRows(data, minChannel) {
  return data.gameVersions.map((mc) => ({
    mc,
    missing: data.items.filter((i) => (i.versions[mc] || 0) < minChannel).map((i) => i.name),
  }));
}

// The newest row with the fewest missing items (rows are newest first).
const fewestOf = (list) => list.reduce((a, r) => (r.missing.length < a.missing.length ? r : a), list[0]);

function renderBest() {
  const result = $("collection-job").querySelector(".result");
  const allowed = Math.max(0, Math.floor(Number($("best-allow").value)) || 0);
  const rows = bestRows(coverage, Number($("best-channel").value));
  const total = coverage.items.length;
  const every = rows.find((r) => !r.missing.length);
  const best = rows.find((r) => r.missing.length <= allowed);
  // Newer than the version with every item (any version when none has them all).
  const fewest = fewestOf(rows.slice(0, every ? rows.indexOf(every) : rows.length).filter((r) => r.missing.length < total));
  const top = best || fewest;
  result.querySelector("h3").textContent = best ? t(allowed ? "bestSome" : "bestAll", { n: allowed, mc: best.mc })
    : fewest ? t("bestFewest", { mc: fewest.mc, n: fewest.missing.length }) : t("bestNone");
  let summary = top ? t("bestCount", { ok: total - top.missing.length, total, loader: coverage.loader }) : t("bestRaise");
  if (allowed && every !== best) summary += " " + (every ? t("bestEvery", { mc: every.mc }) : t("bestNoEvery"));
  if (fewest && fewest !== top) summary += " " + t(every ? "bestAbove" : "bestLeast", { mc: fewest.mc, n: fewest.missing.length });
  if (coverage.report.skipped.length) summary += " " + t("notChecked", { n: coverage.report.skipped.length });
  result.querySelector(".summary").textContent = summary;
  result.querySelector(".note").textContent = t("bestNote");
  result.querySelector(".note").hidden = false;
  // Newest first, down to the version with the fewest missing (with every item, when there is one);
  // versions nothing runs on are left out.
  const shown = rows.slice(0, rows.indexOf(fewestOf(rows)) + 1).filter((r) => r.missing.length < total);
  result.querySelector(".problems").replaceChildren(...shown.map((r) => {
    const use = button(r.mc, () => { $("version").value = r.mc; save(); $("version").focus(); }, "ghost");
    use.setAttribute("aria-label", t("useVersion", { mc: r.mc }));
    const className = !r.missing.length ? "version ok" : r.missing.length <= allowed ? "version warn" : "version";
    const count = t("bestRow", { ok: total - r.missing.length, total }) + (r === fewest ? ` · ${t("fewestTag")}` : "");
    const line = el("li", { className }, use, el("span", { textContent: count }));
    if (r.missing.length) {
      line.append(el("details", {}, el("summary", { textContent: t("bestMissing", { n: r.missing.length }) }), r.missing.join(", ")));
    }
    return line;
  }), ...problemRows(coverage.report));
  $("best-filters").hidden = false;
}
$("best-channel").onchange = () => coverage && renderBest();
$("best-allow").oninput = () => coverage && renderBest();

// -- start --------------------------------------------------------------------

$("lang").onclick = () => {
  lang = lang === "en" ? "pt" : "en";
  save();
  translate();
  if (diagnosis) diagnose(); // findings come in the chosen language
  if (coverage) renderBest();
};
$("guide-open").onclick = () => $("guide").showModal();

combobox($("pack-mc"), () => versions);
combobox($("game-mc"), () => versions);
combobox($("version"), () => versions);
combobox($("loader"), () => loaders, LOADER_COLORS);
$("pack-mc").value = saved.packMc || "";
$("pack-loader").value = saved.packLoader || "";
$("version").value = saved.version || "";
$("loader").value = saved.loader || "fabric";
translate();
showTab(tab);
if (!packDest) {
  invoke("prism_home").then((dir) => { if (dir && !packDest) { packDest = dir; save(); } });
}
invoke("tags").then(([liveVersions, liveLoaders]) => {
  versions = liveVersions;
  if (liveLoaders.length) loaders = liveLoaders;
  if (!$("version").value && versions.length) $("version").value = versions[0];
});
