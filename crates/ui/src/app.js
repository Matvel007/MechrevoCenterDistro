"use strict";
const $ = (q) => document.querySelector(q),
  main = $("main"),
  header = $("header");
const send = (msg) => window.webkit.messageHandlers.ui.postMessage(msg);
const dict = Object.fromEntries(
  Object.entries(app.xml).map(([lang, xml]) => [
    lang,
    Object.fromEntries(
      [...new DOMParser().parseFromString(xml, "application/xml").querySelectorAll("string")].map((e) => [
        e.id,
        e.textContent,
      ]),
    ),
  ]),
);
const languages = { ru: "Русский", en: "English", "zh-CN": "简体中文" };
const locale = app.locale || navigator.language;
const prefs = {
  lang: /^ru/i.test(locale) ? "ru" : /^zh/i.test(locale) ? "zh-CN" : "en",
  motion: true,
  interval: 2,
  startup: false,
  tray: false,
  alerts: false,
  osd: true,
  autoProfiles: false,
  acProfile: "balanced",
  batteryProfile: "power-saver",
};
for (const [k, allowed] of Object.entries({
  lang: Object.keys(languages),
  motion: [true, false],
  interval: [1, 2, 5],
  startup: [true, false],
  tray: [true, false],
  alerts: [true, false],
  osd: [true, false],
  autoProfiles: [true, false],
  acProfile: ["power-saver", "balanced", "performance"],
  batteryProfile: ["power-saver", "balanced", "performance"],
})) {
  if (allowed.includes(app.prefs?.[k])) prefs[k] = app.prefs[k];
}
const t = (id, n) => {
  const s = dict[prefs.lang][id];
  if (!s) throw Error(`missing translation: ${id}`);
  return s.replace("{n}", n);
};
const esc = (text) => text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const events = [];
window.__mcdEvents = events;
function log(message, level = "INFO") {
  events.push(`${new Date().toLocaleTimeString("en-GB")}  ${level}  ${message}`);
  if (events.length > 2000) events.shift();
  if (page === "console" && $("#log")) showLog();
}
let toastTimer;
function notify(key) {
  const o = $("output");
  o.textContent = t(key);
  o.classList.add("visible");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => o.classList.remove("visible"), 1900);
}
function notifyNative(key) {
  if (prefs.alerts) send(`desktop:notify:${t(key)}`);
}
function desktopDone(status, error = "") {
  if (error) {
    notify(error);
    log(t(error), "ERROR");
    return;
  }
  for (const key of ["startup", "tray", "alerts"]) {
    if (status[key] != null) prefs[key] = status[key];
  }
  if (page === "settings") render();
  send("save:" + JSON.stringify(prefs));
}
function trayLost() {
  prefs.tray = false;
  if (page === "settings") render();
  notify("trayLost");
}
window.onerror = (msg, url, line, col, error) =>
  log(`${line}:${col}: ${msg}${error?.stack ? ` ${error.stack}` : ""}`, "ERROR");
window.onunhandledrejection = (e) => log(String(e.reason), "ERROR");
window.__mcdDebug = () => JSON.stringify([historyPoints.length, events.filter((e) => e.includes("  ERROR  "))]);
const categories = ["general", "perf", "cool", "power", "light", "system"];
const processors = ["cpu", "gpu"],
  performanceTabs = ["mode", "spc"],
  coolTabs = ["curve", "auto"];
let page = "home",
  previous = "home",
  coolMode = "curve",
  generalTab = "display",
  batteryTab = "overview";
const label = (id) => t(id === "intensity" ? "brightness" : id === "channel" ? "curveTitle" : id);
const svg = (d, cls = "", size = 24) =>
  `<svg class="${cls}" viewBox="0 0 ${size} ${size}" aria-hidden="true"><path d="${d}"/></svg>`;
const glyphs = {
  home: "M11 3L2 12l9 9M2 12h20",
  search: "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0M15 15l6 6",
  settings:
    "M10 1h4l.5 2.8 1.6.7 2.4-1.6 2.6 2.6-1.6 2.4.7 1.6L23 10v4l-2.8.5-.7 1.6 1.6 2.4-2.6 2.6-2.4-1.6-1.6.7L14 23h-4l-.5-2.8-1.6-.7-2.4 1.6-2.6-2.6 1.6-2.4-.7-1.6L1 14v-4l2.8-.5.7-1.6-1.6-2.4 2.6-2.6 2.4 1.6 1.6-.7Z M8 12a4 4 0 1 0 8 0a4 4 0 1 0-8 0",
  console: "M4 3.5h16q2 0 2 2v13q0 2-2 2H4q-2 0-2-2v-13q0-2 2-2Z M6 8l4 4-4 4m7 0h5",
  min: "M4 12h16",
  max: "M5 5h14v14H5Z",
  close: "M5 5l14 14M19 5L5 19",
  arrow: "M10 5l6 7-9 7",
  eco: "M4 20L16 8M6 17Q0 5 21 2Q21 23 6 17Z",
  balanced: "M2 6h7m5 0h8M2 12h12m5 0h3M2 18h3m5 0h12M9 4h5v4H9Z M14 10h5v4h-5Z M5 16h5v4H5Z",
  turbo: "M3 4l7 8-7 8h6l7-8-7-8ZM15 4l7 8-7 8",
  ac: "M7 2v6m10-6v6M4 8h16q0 10-8 10T4 8M12 18v4",
  lock: "M7 10V7a5 5 0 0 1 10 0v3M5 10h14v11H5Z",
};
const icon = (k) => svg(glyphs[k], "glyph");
const tileIcons = [
  `<svg viewBox="0 0 44 44"><path d="M5 33A19 19 0 1 1 39 33Z M7 22H10 M12 11L14 14 M22 7V11 M34 11L32 14 M34 22H37"/><path class="needle" d="M20 29L22 14L24 29Z"/></svg>`,
  app.art.fan,
  `<svg viewBox="0 0 44 44"><path d="M15 10H7Q3 10 3 14V30Q3 34 7 34H17 M29 10H33Q37 10 37 14V30Q37 34 33 34H25 M41 19V25"/><path class="flash" d="M25 3L12 24H21L18 41L32 19H22Z"/></svg>`,
  `<svg viewBox="0 0 44 44"><path d="M8 5H36Q41 5 41 10V27Q41 31 37 31H7Q3 31 3 27V10Q3 5 8 5Z M22 31V38 M13 38H31 M4 25H40"/><path class="scan" d="M7 8H37"/></svg>`,
  app.art.light,
  app.art.system,
];
const logo =
  '<svg class="logo" viewBox="129 55 242 280"><path fill="currentColor" d="M250 55L129 125V265L138 270L222 222V188L355 113Z M250 335L371 265V125L362 120L278 168V202L145 277Z"/></svg>';
const btn = (key, content = t(key), cls = "") =>
  `<button data-action="${key}" class="${cls}">${content}</button>`;
const tool = (k) =>
  `<button class="tool ${page === k ? "accent" : ""}" data-action="${k}" aria-label="${t(k)}" title="${t(k)}">${icon(k)}</button>`;
function chrome() {
  const preview = ["auto", "curve", "light"].includes(page);
  header.innerHTML = `${btn("home", logo + "MechrevoCenterDistro", "brand")}${preview ? `<small title="${t("notice")}">${t("preview")}</small>` : ""}
 <div class="drag"></div>${btn("search", icon("search") + `<span>${t("search")}</span><kbd>Ctrl K</kbd>`, "finder")}
 ${tool("settings")}${tool("console")}<i></i>${["min", "max", "close"].map(tool).join("")}`;
}
const h = (k) => `<h2>${t(k)}</h2>`;
const panel = (html, cls = "") => `<section class="${cls}">${html}</section>`;
const grid = (...items) => `<div class="grid g${items.length}">${items.join("")}</div>`;
const line = (left, right, cls = "") => `<div class="line ${cls}">${left}${right}</div>`;
const copy = (id, desc) => `<div>${label(id)}${desc ? `<p>${t(desc)}</p>` : ""}</div>`;
const row = (id, content, desc) => line(copy(id, desc), content, "row");
const toggle = (id, desc) => row(id, toggleOnly(id), desc);
const valueText = (id, v) =>
  id === "lang" ? languages[v] :
  id === "interval" ? t("seconds", v) :
  id === "duration" ? t("minutes", v) :
  id === "rate" ? t("hz", v) :
  id === "acProfile" || id === "batteryProfile" ? t({ "power-saver":"eco", balanced:"balanced", performance:"perf" }[v]) :
  (typeof v === "boolean"
    ? t(v ? "on" : "off")
    : typeof v === "number"
      ? v + "%"
      : id === "color"
        ? v
        : t(v));
function select(id, options, disabled = false) {
  return row(
    id,
    `<select aria-label="${label(id)}" data-key="${id}" ${disabled ? "disabled" : ""}>${options.map((v) => `<option value="${v}" ${(prefs[id] ?? state[id]) === v ? "selected" : ""}>${valueText(id, v)}</option>`).join("")}</select>`,
  );
}
const range = (
  id,
) => `<label class="range">${line(label(id), `<b class="accent" id="${id}">${state[id]}%</b>`)}
 <input type="range" min="0" max="100" data-key="${id}" value="${state[id]}" style="--pct:${state[id]}%"></label>`;
const choice = (id, v, html, cls = "") =>
  `<button data-key="${id}" data-value="${v}" aria-pressed="${v === (prefs[id] ?? state[id])}" class="${cls}">${html}</button>`;
const segments = (id, options) =>
  `<div class="segments">${options.map((v) => choice(id, v, id === "channel" ? v.toUpperCase() : valueText(id, v))).join("")}</div>`;
let changingProfile = false;
let manualProfile = false;
function automation(next, previousOnline) {
  if (!prefs.autoProfiles || manualProfile || next?.power?.online == null ||
      previousOnline == null || next.power.online === previousOnline || changingProfile) return;
  const target = next.power.online ? prefs.acProfile : prefs.batteryProfile;
  if (!next.profiles?.includes(target) || next.profile === target) return;
  changingProfile = true;
  log(`${t("autoSwitch")}: ${t(next.power.online ? "ac" : "dc")} → ${valueText("acProfile", target)}`, "INFO");
  send(`profile:${target}`);
}
function profileCards() {
  const choices = data?.profiles ?? [];
  if (!choices.length) return panel(t(data ? "noProfiles" : "loading"));
  return grid(
    ...choices.map((id) => {
      const key = { "power-saver": "eco", balanced: "balanced", performance: "turbo" }[id];
      return `<button class="card" data-profile="${id}" aria-pressed="${data.profile === id}" ${changingProfile ? "disabled" : ""}><div class="symbol">${tileIcons[{ eco: 2, balanced: 5, turbo: 0 }[key]]}</div><div><strong>${t(key === "turbo" ? "perf" : key)}</strong><p>${t(key + "Info")}</p></div></button>`;
    }),
  );
}
function oemCards() {
  const writable = data?.oemModes ?? [];
  const choices = [...writable];
  if (data?.oemMode && !choices.includes(data.oemMode)) choices.unshift(data.oemMode);
  if (!choices.length) return panel(t(data ? data.oemError ?? "oemModeUnavailable" : "loading"));
  return grid(
    ...choices.map((id) => {
      const key = { "power-saver": "eco", balanced: "balanced", performance: "turbo" }[id];
      const locked = !writable.includes(id);
      return `<button class="card" data-oem="${id}" aria-pressed="${data.oemMode === id}" ${locked || changingProfile ? "disabled" : ""}><div class="symbol">${tileIcons[{ eco: 2, balanced: 5, turbo: 0 }[key]]}</div><div><strong>${t(key === "turbo" ? "perf" : key)}</strong><p>${t(locked ? "oemReadOnly" : key + "Info")}</p></div></button>`;
    }),
    `<button class="card locked" disabled>${icon("lock")}<div><strong>${t("customMode")}</strong><p>${t("customModeInfo")}</p></div></button>`,
  );
}
function profileDone(key) {
  changingProfile = false;
  notify(key);
  log(t(key), key === "profileChanged" ? "INFO" : "ERROR");
  if (key === "profileChanged") notifyNative(key);
  send("sample");
  if (page === "mode") render();
}
function oemModeDone(key) {
  changingProfile = false;
  if (key !== "oemModeChanged") notify(key);
  send("sample");
}
function home() {
  return `<div class="hero">${app.art.track}<div class="art">${app.art.laptop}</div>${live("identity", "identity")}</div>
  <div class="tiles">${categories.map((k, i) => btn(k, `<span class="blade"><span class="symbol ${k}">${tileIcons[i]}</span><strong>${t(k)}</strong>${icon("arrow")}</span>`, "tile")).join("")}</div>`;
}
const bars = (n) => `<div class="bar"><i style="width:${n}%"></i></div>`;
function chart(i, mini = false) {
  const time = historyPoints.at(-1)?.time;
  const points = historyPoints.slice(historyPoints.findLastIndex((p) => p.load[i] == null) + 1);
  if (points.length < 2) return "";
  const x = (p) => 320 - ((time - p.time) * 320) / 60000;
  const d = points.map((p) => `${x(p)},${60 - p.load[i] * 0.6}`).join(" ");
  return `<svg viewBox="0 0 320 60" preserveAspectRatio="none" class="trace">
 ${mini ? "" : `<defs><linearGradient id="a${i}" x2="0" y2="1"><stop stop-color="currentColor" stop-opacity=".38"/><stop offset="1" stop-color="currentColor" stop-opacity="0"/></linearGradient></defs><polygon points="${x(points[0])},60 ${d} 320,60" fill="url(#a${i})"/>`}<polyline vector-effect="non-scaling-stroke" points="${d}" fill="none" stroke="currentColor" stroke-width="2"/></svg>`;
}
function performance() {
  return grid(
    panel(h("oemMode") + live("oemCards") + `<p>${t("oemModeInfo")}</p>`),
    panel(h("cpuLoad") + live("loadView")),
  );
}
function spcView() {
  return panel(
    h("spcSettings") +
      `<p>${t("spcInfo")}</p>` +
      lockedToggle("spcCpu") +
      lockedToggle("spcGpu") +
      lockedButton("spcUnavailable"),
  );
}
const toggleOnly = (id) =>
  `<button role="switch" aria-label="${label(id)}" aria-checked="${prefs[id] ?? state[id]}" data-toggle="${id}"></button>`;
const lockedToggle = (id, desc) =>
  row(
    id,
    `<button class="locked" role="switch" aria-label="${label(id)}" aria-checked="false" data-toggle="${id}" disabled>${icon("lock")}</button>`,
    desc ?? "unsupported",
  );
const lockedButton = (id) =>
  `<button class="secondary locked" disabled>${icon("lock")}${t(id)}</button>`;
const lockedSelect = (id, options) =>
  row(
    id,
    `<span class="locked-control">${icon("lock")}<select aria-label="${label(id)}" disabled>${options.map((v) => `<option>${valueText(id, v)}</option>`).join("")}</select></span>`,
    "unsupported",
  );
function processor(i) {
  return grid(
    panel(live(i ? "gpuView" : "cpuView", "processor")),
    panel(
      h(i ? "graphics" : "power") +
        row(i ? "graphics" : "linux", i ? t("none") : live("profileName", "accent")) +
        row(i ? "tgp" : "pl", t("none")) +
        `<p>${t("firmware")}</p>` +
        btn("mode", t("mode"), "primary"),
      "spread",
    ),
  );
}
function graph() {
  const points = curves[state.channel];
  const path = points.map((v, i) => `${i * 100},${100 - v}`).join(" ");
  return `<div class="graph"><svg viewBox="0 0 700 100" preserveAspectRatio="none">
 <defs><linearGradient id="shade" x2="0" y2="1"><stop stop-color="currentColor" stop-opacity=".28"/><stop offset="1" stop-color="currentColor" stop-opacity="0"/></linearGradient></defs>
 <polygon fill="url(#shade)" points="0,100 ${path} 700,100"/><polyline points="${path}" stroke="currentColor" fill="none" stroke-width="3" vector-effect="non-scaling-stroke"/></svg>
 ${[0, 20, 40, 60, 80, 100].map((n) => `<span style="bottom:${n}%">${n}%</span>`).join("")}
 ${points.map((v, i) => `<button role="slider" data-point="${i}" style="left:${(i * 100) / 7}%;bottom:${v}%" aria-label="${30 + 10 * i} °C" aria-valuenow="${v}"></button><em style="left:${(i * 100) / 7}%">${30 + 10 * i}°</em>`).join("")}</div>`;
}
function cooling() {
  if (page === "auto")
    return grid(
      `<div class="rotor">${app.art.fan}</div>`,
      panel(
        h("autoTitle") + `<p>${t("notice")}</p>` + live("fanRows") + btn("curve", t("curveTitle"), "primary"),
      ),
    );
  return `<div class="grid editor">${panel(line(h("curveTitle"), segments("channel", processors)) + `<div title="${t("drag")}">${graph()}</div>` + line(btn("reset", "↶　" + t("reset")), `<span class="accent">${t("localOnly")}</span>`))}
 <div class="stack">${panel(h("fans") + live("fanRows"))}
 ${panel(line(h("boost"), toggleOnly("boost")) + `<p>${t("boostInfo")}</p>` + select("duration", [1, 5, 10]))}</div></div>`;
}
function power() {
  const tabs = ["overview", "charging", "powerFeatures"];
  return `<nav class="subtabs">${tabs.map((tab) => `<button data-tab="battery:${tab}" class="${batteryTab === tab ? "active" : ""}">${t(tab)}</button>`).join("")}</nav>${live("powerView", "stack")}`;
}
let changingCharge = false;
function editCharge(index, op) {
  const pack = batteries()[index];
  if (!pack || changingCharge || !["writable", "authorize"].includes(chargeAccess(pack, op))) return;
  const authorize = chargeAccess(pack, op) === "authorize";
  const before = String(chargeValue(pack, op));
  const dialog = document.createElement("dialog");
  dialog.id = "chargeDialog";
  dialog.innerHTML = `<form><h2>${t(op)} · ${text(pack.id)}</h2>
    <p><label>${t(op)} ${
      op === "charging"
        ? "<select></select>"
        : `<input type="number" required min="${op === "start" ? 0 : (pack.start ?? 0) + 1}" max="${op === "end" ? 100 : (pack.end ?? 100) - 1}"> %`
    }</label></p>
    <div class="actions"><button type="button" class="secondary">${t("close")}</button>
    <button class="primary" type="submit" disabled>${t(authorize ? "authorizeApply" : "apply")}</button></div></form>`;
  const input = dialog.querySelector("select,input");
  if (op === "charging") for (const v of pack.charge_modes) input.add(new Option(v, v));
  input.value = before;
  const apply = dialog.querySelector("[type=submit]");
  input.oninput = () => {
    apply.disabled = !input.validity.valid || input.value === before;
  };
  dialog.querySelector(".secondary").onclick = () => dialog.close();
  dialog.onclose = () => dialog.remove();
  dialog.onsubmit = (e) => {
    e.preventDefault();
    if (apply.disabled || changingCharge) return;
    changingCharge = true;
    send("charging:" + JSON.stringify([pack.id, op, before, input.value]));
    dialog.close();
    document.querySelectorAll("[data-charge]").forEach((b) => (b.disabled = true));
  };
  document.body.append(dialog);
  dialog.showModal();
  input.focus();
}
function chargeDone(key) {
  changingCharge = false;
  notify(key);
  log(t(key), key === "chargeChanged" ? "INFO" : "ERROR");
  if (key === "chargeChanged") notifyNative(key);
  if (page === "power") render();
  send("sample");
}
let changingBrightness = false;
function brightnessDone(key) {
  changingBrightness = false;
  notify(key);
  log(t(key), key === "brightnessChanged" ? "INFO" : "ERROR");
  if (key === "brightnessChanged") notifyNative(key);
  syncBrightness();
  send("sample");
}
function syncBrightness() {
  const slider = $("#panelLevel");
  if (!slider) return;
  const panel = data?.panel;
  slider.disabled = !panel || changingBrightness;
  $("#panelHint").textContent = t(!data ? "loading" : panel ? "panelHint" : "noPanel");
  if (panel && slider.dataset.editing) return;
  delete slider.dataset.editing;
  slider.dataset.token = panel?.token ?? "";
  slider.hidden = !panel;
  slider.style.display = panel ? "block" : "none";
  if (panel) {
    slider.value = Math.max(1, Math.round(panel.percent));
    slider.style.setProperty("--pct", panel.percent + "%");
  }
  $("#panelValue").textContent = percent(panel?.percent);
}
let rates, rateTimer, countdown;
function showRates(next) {
  const box = $("#rates");
  if (!box || $("#rateDialog")) return;
  if (next?.token && next.token === rates?.token && box.children.length) return;
  rates = next;
  if (!rates || rates.modes.length < 2) {
    box.innerHTML = `<p>${t(rates ? "singleRate" : "noRates")}</p>`;
    return;
  }
  box.innerHTML = `<div class="segments">${rates.modes
    .map(
      ([id, hz]) =>
        `<button data-rate="${id}" aria-pressed="${id === rates.active}">${t("hz", fmt(hz, 2))}</button>`,
    )
    .join("")}</div><p>${t("rateHint")}</p>`;
}
function startRate(id) {
  if (!rates || id === rates.active || !rates.modes.some((m) => m[0] === id) || $("#rateDialog")) return;
  const dialog = document.createElement("dialog");
  dialog.id = "rateDialog";
  dialog.innerHTML = `<h2>${t("rate")}</h2><p>${t("loading")}</p>`;
  dialog.oncancel = (e) => {
    e.preventDefault();
    dialog.querySelector("[data-decision=cancel]")?.click();
  };
  document.body.append(dialog);
  dialog.showModal();
  send(`rate:${rates.token}:${id}`);
}
function confirmRate(seconds) {
  const dialog = $("#rateDialog");
  if (!dialog) return send("rateCancel");
  const deadline = Date.now() + seconds * 1000;
  dialog.innerHTML = `<h2>${t("rateQuestion")}</h2><p></p><div class="actions">
    <button class="secondary" data-decision="cancel">${t("rateUndo")}</button>
    <button class="primary" data-decision="keep">${t("rateKeep")}</button></div>`;
  const update = () => {
    const remaining = Math.max(0, Math.ceil((deadline - Date.now()) / 1000));
    dialog.querySelector("p").textContent = t("rateCountdown", remaining);
    if (!remaining) dialog.querySelector("[data-decision=cancel]")?.click();
  };
  update();
  countdown = setInterval(update, 250);
  dialog.querySelector("button").focus();
}
function rateDone(key) {
  clearInterval(countdown);
  $("#rateDialog")?.remove();
  rates = null;
  notify(key);
  log(t(key), ["rateKept", "rateRestored"].includes(key) ? "INFO" : "ERROR");
  if (["rateKept", "rateRestored"].includes(key)) notifyNative(key);
  if (page === "display") send("rates");
  send("sample");
}
function scheduleRates() {
  clearInterval(rateTimer);
  if (page !== "display" || document.hidden) return;
  const refresh = () => {
    if (!$("#rateDialog")) send("rates");
  };
  refresh();
  rateTimer = setInterval(refresh, 5000);
}
function display() {
  return grid(
    panel(
      h("windowDisplay") +
        `<div class="monitor">${live("hz")}</div>` +
        `<div id="rates" aria-label="${t("rate")}">${t("loading")}</div>`,
      "spread",
    ),
    panel(
      h("internalPanel") +
        line(`<label for="panelLevel">${t("brightness")}</label>`, '<b class="accent" id="panelValue"></b>') +
        '<input type="range" min="1" max="100" id="panelLevel" disabled><p id="panelHint"></p>' +
        live("backlights") +
        panel(h("gpuMode") + lockedSelect("gpuMode", ["hybrid", "dgpuOnly"]) + `<p>${t("gpuModeInfo")}</p>`),
      "spread",
    ),
  );
}
function general() {
  const tabs = { display, quick: quickSwitch, additional: () => panel(lockedToggle("advancedBios", "biosPending")) };
  return `<nav class="subtabs">${Object.keys(tabs).map((tab) => `<button data-tab="general:${tab}" class="${generalTab === tab ? "active" : ""}">${t(tab)}</button>`).join("")}</nav>${tabs[generalTab]()}`;
}
const palette = [
  "#f2f6fb",
  "#ff6475",
  "#ffab48",
  "#e4ef60",
  "#61e391",
  "#37e5cf",
  "#629ffb",
  "#ac85f4",
  "#ff84cc",
];
function lighting() {
  return grid(
    panel(
      h("keyboard") +
        `<div class="board ${state.keyboard ? state.effect : "static"}">${app.art.keyboard}</div><p>${t("zone")}</p>`,
      "keys",
    ),
    panel(
      toggle("keyboard") +
        select("effect", ["static", "breathe", "spectrum"]) +
        range("intensity") +
        line(h("color"), `<b class="accent" id="hex">${state.color.toUpperCase()}</b>`) +
        `<div class="colors">${palette.map((c) => choice("color", c, `<i style="background:${c}" aria-label="${c}"></i>`)).join("")}</div><input type="range" aria-label="${t("color")}" id="hue" min="0" max="360" value="${hue(state.color)}">` +
        line(
          `<label class="custom">${t("custom")}<input type="color" data-key="color" value="${state.color}"></label>`,
          btn("reset", t("reset"), "accent"),
        ),
    ),
  );
}
function hue(hex) {
  const [r, g, b] = hex
    .slice(1)
    .match(/../g)
    .map((v) => parseInt(v, 16));
  return (360 + (Math.atan2(Math.sqrt(3) * (g - b), 2 * r - g - b) * 180) / Math.PI) % 360;
}
function tint() {
  const board = $(".board");
  if (board) {
    board.style.setProperty("--led", state.keyboard ? state.color : "#48555c");
    board.style.opacity = state.keyboard ? 0.3 + state.intensity * 0.007 : 0.5;
    $("#hex").textContent = state.color.toUpperCase();
    $(".custom input").value = state.color;
    document
      .querySelectorAll(".colors button")
      .forEach((b) => b.setAttribute("aria-pressed", b.dataset.value === state.color));
  }
}
function system() {
  return grid(
    panel(h("device") + live("hardware", "details")),
    panel(h("monitor") + live("systemMeters") + btn("report", t("report"), "primary")),
  );
}
function quickSwitch() {
  return grid(
    panel(
      h("quickSwitch") +
        lockedToggle("winKeyLock") +
        lockedToggle("fnKeyLock") +
        lockedToggle("copilotKeyLock") +
        row("osd", `<button role="switch" aria-label="${t("osd")}" aria-checked="${!prefs.osd}" data-toggle="osd"></button>`),
    ),
    panel(
      h("spcSettings") +
        `<p>${t("unsupported")}</p>` +
        lockedButton("spcUnavailable"),
    ),
  );
}
function settings() {
  return grid(
    panel(
      h("look") +
        select("lang", Object.keys(languages)) +
        toggle("motion", "motionInfo") +
       select("interval", [1, 2, 5]) +
       line(`<span>${t("version", app.version)}</span>`, btn("github", app.art.github + t("github") + icon("arrow"), "secondary")),
      "spread",
    ),
    panel(h("behavior") + ["startup", "tray", "alerts"].map((id) => toggle(id)).join("") +
      toggle("autoProfiles", "automationInfo") + `<p>${t("profilesInPerformance")}</p>`),
  );
}
const index = {
  mode: ["mode", "linux", "eco", "balanced", "perf"],
  curve: ["curveTitle", "fans", "boost", "duration"],
  power: [
    "charging",
    "charge",
    "start",
    "end",
    "chargeType",
    "wear",
    "cycles",
    "voltage",
    "linux",
    "battery",
  ],
  general: ["general", "display", "quickSwitch"],
  additional: ["additional", "advancedBios"],
  display: ["rate", "brightness", "internalPanel"],
  quick: ["quickSwitch", "winKeyLock", "fnKeyLock", "copilotKeyLock", "osd"],
  spc: ["spcSettings", "spcCpu", "spcGpu"],
  light: ["color", "keyboard", "effect", "effects", "breathe"],
  settings: ["lang", "motion", "interval", "startup", "tray", "alerts", "github", "about"],
  cpu: ["cpu", "linux", "limits"],
  gpu: ["gpu", "graphics", "vram"],
  auto: ["autoTitle"],
  system: ["device", "memory", "export"],
  caps: ["caps", "fanSensors", "keyboardLight", "constraints"],
  console: ["console", "log"],
};
function category(k) {
  return performanceTabs.includes(k) ? "perf" : coolTabs.includes(k) ? "cool" : k === "caps" ? "system" : k;
}
function results(query = "") {
  const q = query.trim().toLocaleLowerCase();
  const found = [];
  for (const [k, keys] of Object.entries(index)) {
    const root = t(category(k));
    const matches = keys.filter((key) => (t(key) + " " + root + " " + k).toLocaleLowerCase().includes(q));
    if (matches.length) found.push(btn(k, `${t(matches[0])}<span>${root}</span>${icon("arrow")}`, "result"));
  }
  return found.join("") || `<p>${t("empty")}</p>`;
}
function search() {
  return `<label class="query">${icon("search")}<input type="search" placeholder="${t("query")}"><kbd>Esc</kbd></label>${h("quick")}<div id="results">${results()}</div>`;
}
let reportSnapshot = "";
function reportText() {
  return [
    t("notice"),
    ...Object.entries(details()).map(([k, v]) => `${t(k)}: ${v || t("none")}`),
    `${t("cpu")}: ${temperature(data?.cpu_temp)} · ${percent(data?.cpu_load)}`,
    `${t("memory")}: ${size(data?.used_bytes)} / ${size(data?.total_bytes)}`,
    ...gpus().map((g) => `${g.name}: ${temperature(g.temp)} · ${percent(g.load)}`),
    ...batteries().flatMap((b) => [
      `${b.id}: ${percent(b.percent)} · ${statusName(b.status)} · ${t("wear")}: ${percent(b.wear)}`,
      ...["charging", "start", "end"].map((op) => {
        const v = chargeValue(b, op);
        return `${t(op)}: ${v == null ? t("none") : op === "charging" ? v : percent(v)} · ${t(chargeAccess(b, op))}`;
      }),
      ...(b.charge_type ? [`${t("chargeType")}: ${b.charge_type}`] : []),
      ...(b.behaviour ? [`${t("chargeBehaviour")}: ${b.behaviour}`] : []),
    ]),
  ].join("\n");
}
function consoleView() {
  const report = page === "report";
  if (report) reportSnapshot = reportText();
  return panel(
    line(
      h(report ? "report" : "log"),
      `<div class="actions">${report ? btn("saveReport", t("saveReport"), "secondary") : btn("clear", t("clear"), "secondary")}${btn("copy", t(report ? "copyReport" : "copy"), "primary")}</div>`,
    ) + `<pre id="log">${report ? esc(reportSnapshot) : ""}</pre>`,
    "console",
  );
}
function showLog() {
  const pre = $("#log");
  pre.textContent = events.join("\n") || t("noEvents");
  pre.scrollTop = pre.scrollHeight;
  document.querySelectorAll(".actions button").forEach((b) => (b.disabled = !events.length));
}
const views = {
  home,
  mode: performance,
  spc: spcView,
  cpu: () => processor(0),
  gpu: () => processor(1),
  curve: cooling,
  auto: cooling,
  power,
  display,
  general,
  light: lighting,
  system,
  quick: quickSwitch,
  caps: () => live("capabilities", "details"),
  settings,
  console: consoleView,
  report: consoleView,
  search,
};
function go(id) {
  if (id === "additional") {
    generalTab = id;
    id = "general";
  }
  if (id === "perf") id = "mode";
  if (id === "cool") id = coolMode;
  if (!views[id]) return;
  if (coolTabs.includes(id)) coolMode = id;
  if (
    ["search", "console", "settings", "report"].includes(id) &&
    !["search", "console", "settings", "report"].includes(page)
  )
    previous = page;
  if (page === id && ["settings", "console"].includes(id)) id = previous;
  page = id;
  log(t(page));
  render();
  main.scrollTop = 0;
}
function back() {
  go(["settings", "console", "search", "report"].includes(page) ? previous : "home");
}
function render() {
  document.documentElement.lang = prefs.lang;
  document.body.className = "dark";
  document.body.classList.toggle("still", !prefs.motion || !app.motion || document.hidden);
  chrome();
  const tabs = { perf: performanceTabs, cool: coolTabs, system: ["system", "caps"] }[category(page)];
  const tabName = (k) => (processors.includes(k) ? k.toUpperCase() : t(k === "system" ? "device" : k));
  main.dataset.page = page;
  const title =
    page === "home"
      ? ""
      : line(
          `<div class="heading">${btn("back", icon("home") + `<span class="sr">${t("home")}</span>`, "back")}<h1>${t(category(page))}</h1></div>`,
          tabs
            ? `<nav>${tabs.map((k) => btn(k, tabName(k), k === page ? "active" : "")).join("")}</nav>`
            : "",
          "title",
        );
  main.innerHTML = title + views[page]();
  scheduleRates();
  syncBrightness();
  $("footer").innerHTML = telemetry();
  fitDashboard();
  if (page === "console") showLog();
  if (page === "search") $("input").focus();
  tint();
  updateDragRegion();
}
// Fit text to the actual WebKit content area, including fractional desktop zoom.
function fitDashboard() {
  const width = main.clientWidth,
    height = main.clientHeight;
  document.body.style.setProperty("--unit", Math.min(width / 1280, height / 616) + "px");
  if (page !== "home") return;
  const info = $(".identity p");
  info.style.fontSize = "";
  if (info.scrollWidth > info.clientWidth)
    info.style.fontSize =
      parseFloat(getComputedStyle(info).fontSize) * Math.max(0.82, info.clientWidth / info.scrollWidth) +
      "px";
}
window.addEventListener("resize", fitDashboard);
// GDK must start the move on the original pointer event, with its input serial.
function updateDragRegion() {
  const { left, right, bottom } = $(".drag").getBoundingClientRect();
  send("drag:" + JSON.stringify([left, right, bottom]));
}
new ResizeObserver(updateDragRegion).observe(header);
let boostTimer;
function change(k, v, repaint = true) {
  if (["startup", "tray", "alerts"].includes(k)) {
    send(`desktop:${k}:${v ? "on" : "off"}`);
    return;
  }
  if (k === "autoProfiles") manualProfile = false;
  const target = Object.hasOwn(prefs, k) ? prefs : state;
  if (typeof target[k] === "number") v = Number(v);
  target[k] = v;
  if (target === prefs) send("save:" + JSON.stringify(prefs));
  log(`${label(k)}: ${valueText(k, v)}`, target === prefs ? "INFO" : "DEMO");
  if (k === "interval") schedule();
  if (k === "boost" || k === "duration") {
    clearTimeout(boostTimer);
    if (state.boost)
      boostTimer = setTimeout(
        () => change("boost", false, page === "curve" || page === "auto"),
        state.duration * 60000,
      );
  }
  if (repaint) render();
}
document.addEventListener("click", (e) => {
  const b = e.target.closest("button");
  if (!b) return;
  const { key, value, toggle, action } = b.dataset;
  if (b.dataset.charge) return editCharge(+b.dataset.pack, b.dataset.charge);
  if (b.dataset.rate) return startRate(+b.dataset.rate);
  if (b.dataset.decision) {
    clearInterval(countdown);
    send(b.dataset.decision === "keep" ? "rateKeep" : "rateCancel");
    $("#rateDialog").innerHTML = `<p>${t("loading")}</p>`;
    return;
  }
  if (b.dataset.tab) {
    const [group, tab] = b.dataset.tab.split(":");
    if (group === "general") generalTab = tab;
    if (group === "battery") batteryTab = tab;
    render();
    return;
  }
  if (b.dataset.oem) {
    const id = b.dataset.oem;
    if (changingProfile || !data?.oemModes?.includes(id) || data.oemMode === id) return;
    changingProfile = true;
    send("oem:" + id);
  } else if (b.dataset.profile) {
    const id = b.dataset.profile;
    if (changingProfile || !data?.profiles?.includes(id) || data.profile === id) return;
    manualProfile = true;
    changingProfile = true;
    document.querySelectorAll("[data-profile]").forEach((el) => (el.disabled = true));
    send("profile:" + id);
    return;
  }
  if (toggle || key) {
    const keyboard = e.detail === 0;
    if (toggle) change(toggle, !(prefs[toggle] ?? state[toggle]));
    else change(key, value);
    if (keyboard)
      $(toggle ? `[data-toggle="${toggle}"]` : `[data-key="${key}"][data-value="${value}"]`)?.focus();
    return;
  }
  switch (action) {
    case "min":
    case "max":
    case "close":
    case "github":
      send(action);
      break;
    case "back":
      back();
      break;
    case "clear":
      events.length = 0;
      showLog();
      break;
    case "saveReport":
      if (page === "report" && reportSnapshot) send("export:" + reportSnapshot);
      break;
    case "copy":
      send("copy:" + (page === "report" ? reportSnapshot : events.join("\n")));
      notify("copied");
      break;
    case "reset":
      if (page === "curve") curves[state.channel] = [...defaults[state.channel]];
      else state.color = sample.color;
      log(`${t(page)}: ${t("reset")}`, "DEMO");
      render();
      break;
    default:
      if (action) go(action);
  }
});
document.addEventListener("input", (e) => {
  const el = e.target,
    k = el.dataset.key;
  if (el.type === "search") $("#results").innerHTML = results(el.value);
  if (el.id === "panelLevel") {
    el.dataset.editing = "1";
    el.style.setProperty("--pct", el.value + "%");
    $("#panelValue").textContent = percent(+el.value);
  } else if (el.id === "hue") {
    const ctx = document.createElement("canvas").getContext("2d");
    ctx.fillStyle = `hsl(${el.value},80%,55%)`;
    state.color = ctx.fillStyle;
    tint();
  } else if (el.type === "range") {
    state[k] = +el.value;
    el.style.setProperty("--pct", el.value + "%");
    $("#" + k).textContent = el.value + "%";
    tint();
  } else if (el.type === "color") {
    state.color = el.value;
    $("#hue").value = hue(el.value);
    tint();
  }
});
document.addEventListener("change", (e) => {
  const el = e.target;
  if (el.id === "panelLevel") {
    delete el.dataset.editing;
    if (el.disabled || !el.dataset.token || el.dataset.token !== data?.panel?.token) {
      syncBrightness();
      return;
    }
    changingBrightness = true;
    el.disabled = true;
    send(`brightness:${el.dataset.token}:${el.value}`);
    syncBrightness();
  } else if (el.id === "hue") change("color", state.color, false);
  else if (el.dataset.key) change(el.dataset.key, el.value, el.tagName === "SELECT");
});
function pointValue(b, v) {
  const values = curves[state.channel],
    i = +b.dataset.point;
  values[i] = Math.max(0, Math.min(100, Math.round(v)));
  b.style.bottom = values[i] + "%";
  b.setAttribute("aria-valuenow", values[i]);
  const points = values.map((p, j) => `${j * 100},${100 - p}`).join(" ");
  $(".graph polygon").setAttribute("points", `0,100 ${points} 700,100`);
  $(".graph polyline").setAttribute("points", points);
}
function logPoint(b) {
  log(
    `${t("curve")} · ${t(state.channel)} · ${30 + 10 * b.dataset.point} °C → ${b.getAttribute("aria-valuenow")}%`,
    "DEMO",
  );
}
main.onpointerdown = (e) => {
  const b = e.target.closest("[data-point]");
  if (!b) return;
  b.setPointerCapture(e.pointerId);
  b.onpointermove = (ev) => {
    const rect = b.parentElement.getBoundingClientRect();
    pointValue(b, ((rect.bottom - ev.clientY) * 100) / rect.height);
  };
  b.onlostpointercapture = () => {
    b.onpointermove = null;
    logPoint(b);
  };
};
document.onkeydown = (e) => {
  if ($("dialog[open]")) return;
  if (page === "home" && ["ArrowUp", "ArrowDown"].includes(e.key)) {
    e.preventDefault();
    const buttons = [...document.querySelectorAll(".tile")],
      i = buttons.indexOf(document.activeElement);
    const d = e.key === "ArrowUp" ? -1 : 1;
    buttons[i < 0 ? (d === 1 ? 0 : buttons.length - 1) : (i + d + buttons.length) % buttons.length].focus();
  }
  if (e.key === "Escape" && page !== "home") back();
  if (e.ctrlKey && e.code === "KeyK") {
    e.preventDefault();
    go("search");
  }
  if (e.key === "Enter" && e.target.type === "search") $(".result")?.click();
  if (e.target.matches("[data-point]") && ["ArrowUp", "ArrowDown"].includes(e.key)) {
    e.preventDefault();
    pointValue(e.target, +e.target.getAttribute("aria-valuenow") + (e.key === "ArrowUp" ? 1 : -1));
    logPoint(e.target);
  }
};
let ticker;
function schedule() {
  clearInterval(ticker);
  if (document.hidden) return;
  send("sample");
  ticker = setInterval(() => send("sample"), prefs.interval * 1000);
}
document.onvisibilitychange = () => {
  scheduleRates();
  document.body.classList.toggle("still", !prefs.motion || !app.motion || document.hidden);
  schedule();
};
log(`${t("started")} · MechrevoCenterDistro ${app.version} · ${app.backend}`);
log(t("notice"));
render();
schedule();
send("desktop:init");
