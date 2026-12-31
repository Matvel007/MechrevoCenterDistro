"use strict";
const $ = (q) => document.querySelector(q),
  main = $("main"),
  header = $("header");
const send = (msg) => {
  if (msg === "sample") {
    if ($('[data-live="mic"]')) msg = "sample:quick";
    else if ($('[data-live="setup"]')) msg = "sample:additional";
  }
  window.webkit.messageHandlers.ui.postMessage(msg);
};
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
const languages = {
  ru: "Русский",
  en: "English",
  de: "Deutsch",
  es: "Español",
  fr: "Français",
  "zh-CN": "简体中文",
};
const defaultLanguage = (tag) => {
  const value = String(tag || "en").toLowerCase();
  return (
    Object.keys(languages).find((code) =>
      code === "zh-CN" ? value.startsWith("zh") : value.startsWith(code),
    ) || "en"
  );
};
const prefs = {
  lang: defaultLanguage(app.locale || navigator.language),
  motion: true,
  interval: 2,
  startup: false,
  startInTray: false,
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
  startInTray: [true, false],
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
const logHistory = Array.isArray(app.log) ? app.log.filter((line) => typeof line === "string") : [];
const events = [];
let logFilter = { level: "all", component: "", query: "" };
let logRequest = 0;
window.__mcdEvents = events;
function log(message, level = "INFO", component = page || "ui") {
  const requestId = `ui-${++logRequest}`;
  const timestamp = new Date().toISOString();
  events.push(`${timestamp}  ${level}  ${component}  ${requestId}  ${message}`);
  if (events.length > 10000) events.shift();
  send("log:" + JSON.stringify([level, component, requestId, message]));
  if (page === "console" && $("#log")) showLog();
}
let toastTimer;
function notify(key, message = t(key)) {
  const o = $("output");
  o.textContent = message;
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
  for (const key of ["startup", "startInTray", "tray", "alerts"]) {
    if (status[key] != null) prefs[key] = status[key];
  }
  syncControls();
  send("save:" + JSON.stringify(prefs));
}
function trayLost() {
  prefs.tray = false;
  syncControls();
  notify("trayLost");
}
function trayHome() {
  if ($("#rateDialog")) {
    clearInterval(countdown);
    send("rateCancel");
    $("#rateDialog").remove();
  }
  for (const dialog of document.querySelectorAll("dialog[open]")) dialog.close();
  previous = "home";
  generalTab = "display";
  batteryTab = "overview";
  go("home");
}
function trayMenuAction(action, enabled) {
  if (action === "startup" || action === "startInTray" || action === "tray") {
    send(`desktop:${action}:${enabled ? "on" : "off"}`);
  }
}
window.onerror = (msg, url, line, col, error) =>
  log(`${line}:${col}: ${msg}${error?.stack ? ` ${error.stack}` : ""}`, "ERROR");
window.onunhandledrejection = (e) => log(String(e.reason), "ERROR");
window.__mcdDebug = () => JSON.stringify([historyPoints.length, events.filter((e) => e.includes("  ERROR  "))]);
const categories = ["general", "perf", "cool", "power", "light", "system"];
const processors = ["cpu", "gpu"],
  performanceTabs = ["mode", ...processors],
  coolTabs = ["curve", "auto"];
let page = "home",
  previous = "home",
  generalTab = "display",
  batteryTab = "overview",
  pendingPage = null;
const label = (id) => t(id === "intensity" ? "brightness" : id);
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
const tileIcons = {
  general: svg(glyphs.settings),
  perf: `<svg viewBox="0 0 44 44"><path d="M8 5H36Q41 5 41 10V27Q41 31 37 31H7Q3 31 3 27V10Q3 5 8 5Z M22 31V38 M13 38H31 M4 25H40"/><path class="scan" d="M7 8H37"/></svg>`,
  cool: app.art.fan,
  power: `<svg viewBox="0 0 44 44"><path d="M15 10H7Q3 10 3 14V30Q3 34 7 34H17 M29 10H33Q37 10 37 14V30Q37 34 33 34H25 M41 19V25"/><path class="flash" d="M25 3L12 24H21L18 41L32 19H22Z"/></svg>`,
  light: app.art.light,
  system: app.art.system,
};
const profileIcons = {
  eco: tileIcons.power,
  balanced: svg(glyphs.balanced),
  turbo: `<svg viewBox="0 0 44 44"><path d="M5 33A19 19 0 1 1 39 33Z M7 22H10 M12 11L14 14 M22 7V11 M34 11L32 14 M34 22H37"/><path class="needle" d="M20 29L22 14L24 29Z"/></svg>`,
};
const logo =
  '<svg class="logo" viewBox="129 55 242 280"><path fill="currentColor" d="M250 55L129 125V265L138 270L222 222V188L355 113Z M250 335L371 265V125L362 120L278 168V202L145 277Z"/></svg>';
const btn = (key, content = t(key), cls = "") =>
  `<button data-action="${key}" class="${cls}">${content}</button>`;
const tool = (k) =>
  `<button class="tool ${page === k ? "accent" : ""}" data-action="${k}" aria-label="${t(k)}" title="${t(k)}">${icon(k)}</button>`;
function chrome() {
  header.innerHTML = `${btn("home", logo + "MechrevoCenterDistro", "brand")}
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
  id, step = 1,
) => `<label class="range">${line(label(id), `<b class="accent" id="${id}">${state[id]}%</b>`)}
 <input type="range" min="0" max="100" step="${step}" data-key="${id}" value="${state[id]}" style="--pct:${state[id]}%"></label>`;
const choice = (id, v, html, cls = "") =>
  `<button data-key="${id}" data-value="${v}" aria-pressed="${v === (prefs[id] ?? state[id])}" class="${cls}">${html}</button>`;
let changingProfile = false;
let lastOnline, autoReason;
let sourceChanged = false;
function automation(next) {
  const online = next.power.online;
  if (online == null) return;
  if (lastOnline != null && online !== lastOnline) sourceChanged = prefs.autoProfiles;
  lastOnline = online;
  // Reconcile against a fresh sample after any in-flight change, never a queued target.
  if (!prefs.autoProfiles || !sourceChanged || changingProfile || !next.profiles?.length) return;
  sourceChanged = false;
  const target = online ? prefs.acProfile : prefs.batteryProfile;
  if (next.profile === target) return;
  if (!next.profiles.includes(target)) {
    log(t("profileUnavailable", valueText("acProfile", target)), "ERROR");
    return;
  }
  changingProfile = true;
  autoReason = { online, target };
  pendingProfileLog = { before: next.profile, target };
  log(
    `${t("auto")} · ${t("linux")}: ${next.profile ?? t("none")} → ${target} · ${t(online ? "ac" : "battery")}`,
    "INFO",
    "performance.profile",
  );
  send(`profile:${target}`);
}
function profileCards() {
  const choices = data?.profiles ?? [];
  if (!choices.length) return panel(t(data ? "noProfiles" : "loading"));
  return grid(
    ...choices.map((id) => {
      const key = { "power-saver": "eco", balanced: "balanced", performance: "turbo" }[id];
      return `<button class="card" data-profile="${id}" aria-pressed="${data.profile === id}" ${changingProfile ? "disabled" : ""}><div class="symbol">${profileIcons[key]}</div><div><strong>${t(key === "turbo" ? "perf" : key)}</strong><p>${t(key + "Info")}</p></div></button>`;
    }),
  );
}
function oemCards() {
  const custom = fanCustomActive() || data?.fanStatus?.includes("custom=true");
  const writable = data?.oemModes ?? [];
  const choices = [...writable];
  if (data?.oemMode && !choices.includes(data.oemMode)) choices.unshift(data.oemMode);
  if (!choices.length) return panel(t(data ? data.oemError ?? "oemModeUnavailable" : "loading"));
  return grid(
    ...choices.map((id) => {
      const key = { "power-saver": "eco", balanced: "balanced", performance: "turbo" }[id];
      const locked = !writable.includes(id);
      return `<button class="card" data-oem="${id}" aria-pressed="${!custom && data.oemMode === id}" ${locked || changingProfile ? "disabled" : ""}><div class="symbol">${profileIcons[key]}</div><div><strong>${t(key === "turbo" ? "perf" : key)}</strong><p>${t(locked ? "oemReadOnly" : key + "Info")}</p></div></button>`;
    }),
    `<button class="card" data-action="curve" aria-pressed="${!!custom}" ${!fanWriteEnabled() || changingProfile ? "disabled" : ""}><div class="symbol">${tileIcons.cool}</div><div><strong>${t("customMode")}</strong><p>${t(fanWriteEnabled() ? "customModeInfo" : "fanWriteUnverified")}</p></div></button>`,
  );
}
let pendingProfileLog = null;
function profileDone(key) {
  changingProfile = false;
  const ok = key === "profileChanged";
  let message = t(key);
  if (autoReason) {
    const reason = t(autoReason.online ? "autoAc" : "autoBattery", valueText("acProfile", autoReason.target));
    message = ok ? reason : `${reason} — ${message}`;
    autoReason = null;
  } else if (ok && prefs.autoProfiles) {
    change("autoProfiles", false, false);
    message = t("manualApplied");
  }
  notify(key, message);
  const detail = pendingProfileLog
    ? ` · ${pendingProfileLog.before ?? t("none")} → ${pendingProfileLog.target} · ${key}`
    : ` · ${key}`;
  log(`${message}${detail}`, ok ? "INFO" : "ERROR", "performance.profile");
  pendingProfileLog = null;
  if (prefs.alerts) send(`desktop:notify:${message}`);
  send("sample");
  if (["mode", "power", "settings"].includes(page)) render();
}
function oemModeDone(key) {
  changingProfile = false;
  if (key === "oemModeChanged" && !editingCurve() && curvePreset !== "local") {
    curvePreset = "auto";
    loadedMode = null;
  }
  if (key !== "oemModeChanged") notify(key);
  send("sample");
}
function home() {
  return `<div class="hero">${app.art.track}<div class="art">${app.art.laptop}</div>${live("identity", "identity")}</div>
  <div class="tiles">${categories.map(k => btn(k, `<span class="blade"><span class="symbol ${k}">${tileIcons[k]}</span><strong>${t(k)}</strong>${icon("arrow")}</span>`, "tile")).join("")}</div>`;
}
const bars = (n) => `<div class="bar"><i style="width:${n}%"></i></div>`;
function chart(i, mini = false, series = "load") {
  const time = historyPoints.at(-1)?.time;
  const points = historyPoints.slice(historyPoints.findLastIndex((p) =>
    p[series]?.[i] == null || (series === "pwm" && (p.mode !== data.oemMode || p.online !== data.power.online))) + 1);
  if (points.length < 2) return "";
  const x = (p) => 320 - ((time - p.time) * 320) / 60000;
  const spark = mini && series === "load";
  const ceiling = spark ? Math.ceil(Math.max(10, ...points.map(p => p.load[i])) / 10) * 10 : 100;
  const d = points.map((p) => `${x(p)},${60 - p[series][i] * 60 / ceiling}`).join(" ");
  return `<svg viewBox="0 0 320 60" preserveAspectRatio="none" class="trace">
 ${spark ? `<title>${t("load")}: ${percent(points.at(-1).load[i])} · ${t("loadScale",ceiling)}</title>` : ""}
 ${mini ? "" : `<defs><linearGradient id="a${i}" x2="0" y2="1"><stop stop-color="currentColor" stop-opacity=".38"/><stop offset="1" stop-color="currentColor" stop-opacity="0"/></linearGradient></defs><polygon points="${x(points[0])},60 ${d} 320,60" fill="url(#a${i})"/>`}<polyline vector-effect="non-scaling-stroke" points="${d}" fill="none" stroke="currentColor" stroke-width="2"/></svg>`;
}
function performanceView() {
  return grid(
    panel(h("oemMode") + live("oemCards") + `<p>${t("oemModeInfo")}</p>`),
    panel(h("cpuLoad") + live("loadView")),
  );
}
const toggleOnly = (id) =>
  `<button role="switch" aria-label="${label(id)}" aria-checked="${prefs[id] ?? state[id]}" data-toggle="${id}"></button>`;
const lockedToggle = (id, desc) =>
  row(
    id,
    `<button role="switch" aria-label="${label(id)}" aria-checked="false" data-toggle="${id}" disabled></button>`,
    desc ?? "unsupported",
  );
const lockedButton = (id) =>
  `<button class="secondary" disabled>${t(id)}</button>`;
const lockedSelect = (id, options) =>
  row(
    id,
    `<select aria-label="${label(id)}" disabled>${options.map((v) => `<option>${valueText(id, v)}</option>`).join("")}</select>`,
    "unsupported",
  );
function processor(i) {
  return grid(
    panel(live(i ? "gpuView" : "cpuView", "processor")),
    panel(
      h(i ? "graphics" : "power") +
        (i ? live("panelGpu") : row("linux", live("profileName", "accent")) + live("turbo")) +
        row(i ? "tgp" : "pl", t("none")) +
        `<p>${t("firmware")}</p>` +
        btn("mode", t("mode"), "primary"),
      "spread",
    ),
  );
}
function cooling() {
  if (page === "auto")
    return grid(
      `<div class="rotor">${app.art.fan}</div>`,
      panel(
        h("autoTitle") + live("fanControl") + live("fanBoost") + live("pwmRows") + live("fanRows") + btn("curve", t("curveTitle"), "primary"),
      ),
    );
  return curveEditor();
}
function power() {
  const tabs = ["overview", "linuxTab"];
  if (hasChargeControls()) tabs.splice(1, 0, "charging");
  if (!tabs.includes(batteryTab)) batteryTab = "overview";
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
    const requested = input.value;
    log(`${t(op)} · ${text(pack.id)}: ${before} → ${requested}`, "INFO", "power.charging");
    send("charging:" + JSON.stringify([pack.id, op, before, requested]));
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
  log(t(key), key === "chargeChanged" ? "INFO" : "ERROR", "power.charging");
  if (key === "chargeChanged") notifyNative(key);
  if (page === "power") render();
  send("sample");
}
function turboDone(key) {
  turboBusy = false;
  notify(key);
  log(t(key), key === "turboApplied" ? "INFO" : "ERROR", "performance.turbo");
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
let pendingRateLog = null;
function showRates(next) {
  const box = $("#rates");
  if (!box || $("#rateDialog")) return;
  if (next?.token && next.token === rates?.token && box.children.length) return;
  rates = next;
  if (rates?.unavailable) {
    box.innerHTML = `<p>${t(rates.unavailable === "kdeOnly" ? "noRatesKde" : "noRatesLayout")}</p>`;
    return;
  }
  const target = rates?.name ? `<p class="accent">${text(rates.name)}</p>` : "";
  if (!rates || rates.modes.length < 2) {
    box.innerHTML = target + `<p>${t(rates ? "singleRate" : "noRates")}</p>`;
    return;
  }
  box.innerHTML = target + `<div class="segments">${rates.modes
    .map(
      ([id, hz]) =>
        `<button data-rate="${id}" aria-pressed="${id === rates.active}">${t("hz", fmt(hz, 2))}</button>`,
    )
    .join("")}</div>`;
}
function startRate(id) {
  if (!rates || id === rates.active || !rates.modes.some((m) => m[0] === id) || $("#rateDialog")) return;
  const before = rates.modes.find(([mode]) => mode === rates.active)?.[1];
  const target = rates.modes.find(([mode]) => mode === id)?.[1];
  pendingRateLog = { before, target, id };
  log(
    `${t("rate")}: ${t("hz", fmt(before, 2))} → ${t("hz", fmt(target, 2))} · ID=${id} · ${t("seconds", 15)}`,
    "INFO",
    "display.rate",
  );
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
  const detail = pendingRateLog
    ? ` · ${t("hz", fmt(pendingRateLog.before, 2))} → ${t("hz", fmt(pendingRateLog.target, 2))} · ${key}`
    : ` · ${key}`;
  log(
    `${t(key)}${detail}`,
    ["rateKept", "rateRestored"].includes(key) ? "INFO" : "ERROR",
    "display.rate",
  );
  pendingRateLog = null;
  if (["rateKept", "rateRestored"].includes(key)) notifyNative(key);
  if ($("#rates")) send("rates");
  send("sample");
}
function scheduleRates() {
  clearInterval(rateTimer);
  if (!$("#rates") || document.hidden) return;
  const refresh = () => {
    if (!$("#rateDialog")) send("rates");
  };
  refresh();
  rateTimer = setInterval(refresh, 5000);
}
let muxBusy = false;
function muxControls() {
  const m = data?.mux;
  const pending = m && m.active !== m.requested;
  const key = v => v === 4 ? "hybrid" : "dgpuOnly";
  const buttons = [4, 2].map(v => {
    const disabled = !m?.writable || pending || muxBusy || m.active === v;
    return `<button data-mux="${v === 4 ? "hybrid" : "dgpu"}" aria-pressed="${m?.active === v}" ${disabled ? "disabled" : ""}>${t(key(v))}</button>`;
  }).join("");
  const hint = !m ? "gpuModeInfo" : !m.writable ? "muxReadOnly" : muxBusy ? "loading" :
    m.failed ? "muxMismatch" : pending ? "muxPending" : "muxHint";
  return `<div class="segments">${buttons}</div><p>${t(hint, pending ? t(key(m.requested)) : "")}</p>` +
    (pending && m.writable ? `<div class="actions"><button class="secondary" data-mux="cancel" ${muxBusy ? "disabled" : ""}>${t("muxUndo")}</button>` +
      (m.failed ? "" : `<button class="primary" data-mux="restart" ${muxBusy ? "disabled" : ""}>${t("muxRestart")}</button>`) + `</div>` : "");
}
function askMux(action) {
  if (muxBusy || !data?.mux?.writable || $("#muxDialog")) return;
  const dialog = document.createElement("dialog");
  dialog.id = "muxDialog";
  dialog.innerHTML = `<h2>${t("gpuMode")}</h2><p>${action === "restart" ? t("muxRestartConfirm") : action === "cancel" ? t("muxUndo") :
    t("muxConfirm", t(action === "hybrid" ? "hybrid" : "dgpuOnly"))}</p>
    <div class="actions"><button class="secondary">${t("close")}</button><button class="primary">${t(action === "restart" ? "muxRestart" : "apply")}</button></div>`;
  dialog.onclose = () => dialog.remove();
  dialog.querySelector(".secondary").onclick = () => dialog.close();
  dialog.querySelector(".primary").onclick = () => {
    dialog.close();
    muxBusy = true;
    render();
    send("mux:" + action);
  };
  document.body.append(dialog);
  dialog.showModal();
}
function muxDone(key) {
  muxBusy = false;
  log(t(key), ["muxSaved","muxCancelled"].includes(key) ? "INFO" : "ERROR");
  notify(key);
  send("sample");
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
        panel(h("gpuMode") + live("panelGpu") + live("muxControls")),
      "spread",
    ),
  );
}
let winBusy = false;
function winDone(key) {
  notify(key);
  log(t(key), key === "winApplied" ? "INFO" : "ERROR");
  send("sample");
  setTimeout(() => {
    winBusy = false;
    const region = $('[data-live="win"]');
    if (region) {
      region._last = null;
      updateLive(region, regions.win());
      send("sample");
    }
  }, 1550);
}
let quickBusy = false;
function quickDone(key) {
  quickBusy = false;
  notify(key);
  log(t(key), ["micApplied", "setupApplied", "cameraApplied", "fnApplied", "menuApplied"].includes(key) ? "INFO" : "ERROR");
  for (const el of document.querySelectorAll('[data-live="setup"],[data-live="mic"],[data-live="camera"],[data-live="cpuMenu"],[data-live="fnLock"]')) el._last = null;
  send("sample");
}
function quickToggle(action, label, active, hint) {
  return line(`<div>${t(label)}<p>${hint}</p></div>`,
    `<button role="switch" aria-label="${t(label)}" aria-checked="${active}" data-action="${action}" ${quickBusy ? "disabled" : ""}></button>`, "row");
}
function additional() {
  return grid(
    panel(h("setupTitle") + live("setup")),
    panel(h("advancedBios") + live("cpuMenu")),
  );
}
function general() {
  const tabs = { display, quick: quickSwitch, additional };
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
let keyboardBusy = false;
let keyboardTarget = null;
let lastLevel = 100;
const hexByte = n => n.toString(16).padStart(2, "0");
function ensureVisibleColor() {
  if (state.color.toLowerCase() === "#000000") state.color = palette[5];
}
function keyboardDraft() {
  const rgb = state.color.slice(1).match(/../g).map(c => hexByte(Math.round(parseInt(c, 16) * 50 / 255)));
  return rgb.join("") + hexByte(state.keyboard ? Math.round(state.intensity / 25) : 0) +
    (state.effect === "spectrum" ? "01" : "00");
}
function readKeyboard() {
  const token = data?.keyboard?.token;
  if (!token) {
    Object.assign(state, sample);
    return;
  }
  const [r,g,b,level,fade] = token.match(/../g).map(s => parseInt(s,16));
  state.color = "#" + [r,g,b].map(n => hexByte(Math.round(n * 255 / 50))).join("");
  state.keyboard = level > 0;
  state.intensity = level * 25;
  if (level) lastLevel = state.intensity;
  state.effect = fade ? "spectrum" : "static";
}
function keyboardDone(key) {
  keyboardBusy = false;
  notify(key);
  log(t(key), key === "keyboardApplied" ? "INFO" : "ERROR");
  // A successful apply already includes controller readback verification.
  if (key === "keyboardApplied" && keyboardTarget && data?.keyboard)
    data.keyboard = { ...data.keyboard, token: keyboardTarget };
  keyboardTarget = null;
  if (page === "light") {
    readKeyboard();
    render();
  }
  send("sample");
}
function lighting() {
  const k = data?.keyboard;
  return grid(
    panel(
      line(h("keyboard"),`<small>${t("zone")}</small>`) +
        `<div class="board ${state.keyboard ? state.effect : "static"}">${app.art.keyboard}</div>` +
        live("lightingZones"),
      "keys",
    ),
    panel(
      (k ? "" : h("preview")) + toggle("keyboard") +
        select("effect", k ? ["static", "spectrum"] : ["static", "breathe", "spectrum"]) +
        range("intensity", k ? 25 : 1) +
        line(h("color"), `<b class="accent" id="hex">${state.color.toUpperCase()}</b>`) +
        `<div class="colors">${palette.map((c) => choice("color", c, `<i style="background:${c}" aria-label="${c}"></i>`)).join("")}</div><input type="range" aria-label="${t("color")}" id="hue" min="0" max="360" value="${hue(state.color)}">` +
        line(
          `<label class="custom">${t("custom")}<input type="color" data-key="color" value="${state.color}"></label>`,
          k ? "" : btn("reset", t("reset"), "accent"),
        ) + (k ? line(btn("reset", t("reset"), "accent"),
          `<button class="primary" data-action="applyKeyboard" disabled>${t("apply")}</button>`) : ""),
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
    const apply = $('[data-action="applyKeyboard"]');
    if (apply) apply.disabled = keyboardBusy || !data?.keyboard?.writable || keyboardDraft() === data.keyboard.token;
    board.classList.toggle("spectrum", state.keyboard && state.effect === "spectrum");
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
  return panel(h("device") + live("hardware", "details") + btn("report", t("report"), "primary"));
}
let padBusy = false;
function padDone(key) {
  padBusy = false;
  notify(key);
  log(t(key), key === "padApplied" ? "INFO" : "ERROR");
  const region = $('[data-live="pad"]');
  if (region) region._last = null;
  send("sample");
}
function quickSwitch() {
  return grid(
    panel(
      h("quickSwitch") +
        live("pad") +
        live("mic") +
        live("camera") +
        row("osd", `<button role="switch" aria-label="${t("osd")}" aria-checked="${!prefs.osd}" data-toggle="osd"></button>`),
    ),
    `<div class="stack">${panel(h("keyboard") + live("win") +
        live("fnLock"))}</div>`,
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
    panel(h("behavior") + ["startup", "startInTray", "tray", "alerts"].map((id) => toggle(id)).join("") +
      toggle("autoProfiles", "automationInfo") + `<p>${t("profilesInPerformance")}</p>`),
  );
}
const index = {
  mode: ["mode", "linux", "eco", "balanced", "perf"],
  curve: ["curveTitle", "fans", "boost", "openCurve", "saveCurve"],
  power: [
    "charge",
    "autoProfiles",
    "acProfile",
    "batteryProfile",
    "wear",
    "cycles",
    "voltage",
    "linux",
    "battery",
  ],
  general: ["general", "display", "quickSwitch"],
  additional: ["additional", "advancedBios", "cpuMenu", "setupNext"],
  display: ["rate", "brightness", "internalPanel"],
  quick: ["quickSwitch", "lightTouchpad", "micMute", "camera", "winKeyLock", "fnKeyLock", "osd"],
  light: ["color", "keyboard", "effect", "effects", "breathe", "lightingZones", "lightBar", "lightLogo"],
  settings: ["lang", "motion", "interval", "startup", "startInTray", "tray", "alerts", "github", "about"],
  cpu: ["cpu", "turboDisable", "linux", "limits"],
  gpu: ["gpu", "graphics", "vram"],
  auto: ["autoTitle"],
  system: ["device", "memory", "export"],
  console: ["console", "log"],
};
function category(k) {
  return performanceTabs.includes(k) ? "perf" : coolTabs.includes(k) ? "cool" : k;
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
    ...Object.entries(details()).map(([k, v]) => `${t(k)}: ${k === "serial" ? t("serialHidden") : v || t("none")}`),
    `${t("cpu")}: ${temperature(data?.cpu_temp)} · ${percent(data?.cpu_load)}`,
    `${t("memory")}: ${size(data?.used_bytes)} / ${size(data?.total_bytes)}`,
    ...gpus().map((g) => `${g.name}: ${temperature(g.temp)} · ${percent(g.load)}`),
    ...batteries().flatMap((b) => [
      `${b.id}: ${percent(b.percent)} · ${statusName(b.status)} · ${t("wear")}: ${percent(b.wear)}`,
      ...["charging", "start", "end"].filter(op => chargeValue(b, op) != null).map((op) => {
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
  const filters = report ? "" : `<div class="log-filters">
    <label>${t("logLevel")} <select id="logLevel">
      <option value="all">${t("logAll")}</option>
      <option value="ERROR">${t("logError")}</option>
      <option value="WARN">${t("logWarn")}</option>
      <option value="INFO">${t("logInfo")}</option>
    </select></label>
    <label>${t("logComponent")} <input id="logComponent" type="search" placeholder="${t("logComponentPlaceholder")}"></label>
    <label>${t("logSearch")} <input id="logSearch" type="search" placeholder="${t("logSearchPlaceholder")}"></label>
  </div>`;
  return panel(
    line(
      h(report ? "report" : "log"),
      `<div class="actions">${report ? btn("saveReport", t("saveReport"), "secondary") : btn("clear", t("clear"), "secondary")}${!report ? btn("diagnosticsExport", t("diagnosticsExport"), "secondary") : ""}${btn("copy", t(report ? "copyReport" : "copy"), "primary")}</div>`,
    ) + filters + `<pre id="log">${report ? esc(reportSnapshot) : ""}</pre>`,
    "console",
  );
}
function parseLog(line) {
  const match = line.match(/^(\S+)\s{2}(\S+)\s{2}(\S+)\s{2}(\S+)\s{2}(.*)$/);
  return match
    ? { timestamp: match[1], level: match[2], component: match[3], requestId: match[4], message: match[5] }
    : { timestamp: "", level: "", component: "", requestId: "", message: line };
}
function allEvents() {
  return logHistory.concat(events);
}
function filteredEvents() {
  const query = logFilter.query.trim().toLocaleLowerCase();
  const component = logFilter.component.trim().toLocaleLowerCase();
  return allEvents().filter((line) => {
    const item = parseLog(line);
    return (logFilter.level === "all" || item.level === logFilter.level)
      && (!component || item.component.toLocaleLowerCase().includes(component))
      && (!query || `${item.message} ${item.component} ${item.requestId}`.toLocaleLowerCase().includes(query));
  });
}
function showLog() {
  const pre = $("#log");
  const count = logHistory.length + events.length;
  pre.textContent = filteredEvents().join("\n") || t(count ? "noFilteredEvents" : "noEvents");
  pre.scrollTop = pre.scrollHeight;
  document.querySelectorAll(".actions button").forEach((b) => (b.disabled = !count));
  const level = $("#logLevel");
  const component = $("#logComponent");
  const query = $("#logSearch");
  if (level) level.value = logFilter.level;
  if (component && component.value !== logFilter.component) component.value = logFilter.component;
  if (query && query.value !== logFilter.query) query.value = logFilter.query;
}
const views = {
  home,
  mode: performanceView,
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
  settings,
  console: consoleView,
  report: consoleView,
  search,
};
function go(id) {
  const entering = category(id) !== category(page);
  const requestedGeneralTab = ["additional", "quick"].includes(id) ? id : null;
  if (id === "light") readKeyboard();
  if (requestedGeneralTab) id = "general";
  if (id === "general" && entering && !requestedGeneralTab) generalTab = "display";
  if (requestedGeneralTab) generalTab = requestedGeneralTab;
  if (id === "perf" && entering) id = "mode";
  if (id === "cool") id = fanCustomActive() ? "curve" : "auto";
  if (id === "power" && entering) batteryTab = "overview";
  if (id === "system" && entering) id = "system";
  if (id === "perf") id = "mode";
  if (!views[id]) return;
  if (
    ["search", "console", "settings", "report"].includes(id) &&
    !["search", "console", "settings", "report"].includes(page)
  )
    previous = page;
  if (page === id && ["settings", "console"].includes(id)) id = previous;
  const hardwarePage = ["general", "perf", "cool", "power", "light", "system"].includes(category(id));
  if (!data && hardwarePage) {
    page = id;
    pendingPage = id;
    send("sample");
    return;
  }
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
  const tabs = { perf: performanceTabs, cool: coolTabs }[category(page)];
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
  // Fresh markup already holds the current regions; remember it so the next
  // sample does not replace identical nodes (and replay switch animations).
  for (const el of main.querySelectorAll("[data-live]")) el._last = regions[el.dataset.live]();
  if ($('[data-live="mic"],[data-live="setup"]')) send("sample");
  if (page === "curve") syncCurve();
  scheduleRates();
  syncBrightness();
  $("footer").innerHTML = telemetry();
  fitDashboard();
  if (page === "console") showLog();
  if (page === "search") $("input").focus();
  tint();
  updateDragRegion();
}
function syncControls() {
  for (const el of document.querySelectorAll("[data-toggle]")) {
    const key = el.dataset.toggle;
    if (!Object.hasOwn(prefs, key)) continue;
    const checked = String(prefs[key]);
    if (el.getAttribute("aria-checked") !== checked) el.setAttribute("aria-checked", checked);
  }
  for (const el of document.querySelectorAll("[data-key]")) {
    const key = el.dataset.key;
    if (Object.hasOwn(prefs, key)) el.value = prefs[key];
  }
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
function change(k, v, repaint = true) {
  if (page === "light" && data?.keyboard && ["keyboard","color","effect","intensity"].includes(k)) {
    if (k === "intensity") {
      state.intensity = Number(v);
      state.keyboard = state.intensity > 0;
      if (state.keyboard) {
        lastLevel = state.intensity;
        ensureVisibleColor();
      }
    } else if (k === "keyboard") {
      state.keyboard = Boolean(v);
      state.intensity = state.keyboard ? lastLevel : 0;
      if (state.keyboard) ensureVisibleColor();
      const control = $('[data-toggle="keyboard"]');
      const checked = String(state.keyboard);
      if (control && control.getAttribute("aria-checked") !== checked)
        control.setAttribute("aria-checked", checked);
      const slider = $('input[data-key="intensity"]');
      if (slider) {
        slider.value = state.intensity;
        slider.style.setProperty("--pct", state.intensity + "%");
      }
      const label = $("#intensity");
      if (label) label.textContent = state.intensity + "%";
      tint();
      return;
    } else {
      state[k] = v;
      if (!state.keyboard) {
        state.keyboard = true;
        state.intensity = lastLevel;
      }
      if (k !== "color") ensureVisibleColor();
    }
    render();
    return;
  }
  if (["startup", "startInTray", "tray", "alerts"].includes(k)) {
    send(`desktop:${k}:${v ? "on" : "off"}`);
    return;
  }
  if (k === "autoProfiles") sourceChanged = false;
  const target = Object.hasOwn(prefs, k) ? prefs : state;
  if (typeof target[k] === "number") v = Number(v);
  target[k] = v;
  if (target === prefs) send("save:" + JSON.stringify(prefs));
  log(`${label(k)}: ${valueText(k, v)}`, target === prefs ? "INFO" : "DEMO");
  if (k === "interval") schedule();
  if (repaint) render();
  else syncControls();
}
document.addEventListener("click", (e) => {
  const b = e.target.closest("button");
  if (!b) return;
  const { key, value, toggle, action } = b.dataset;
  if (b.dataset.mux) {
    if (!b.disabled) askMux(b.dataset.mux);
    return;
  }
  if (action === "fanBoost") {
    if (boostPending || b.disabled) return;
    boostPending = true;
    b.disabled = true;
    send(b.getAttribute("aria-checked") === "true" ? "boost:off" : "boost:on");
    return;
  }
  if (page === "mode" && action === "curve" && !editingCurve()) {
    curvePreset = "local";
    followCurve(true);
  }
  if (action === "restoreCurve") {
    send("restoreCurve");
    return;
  }
  if (page === "curve") {
    if (b.dataset.preset && !editingCurve()) {
      curvePreset = b.dataset.preset;
      followCurve(true);
      return;
    }
    if (b.dataset.channel) {
      channel = b.dataset.channel;
      selected = 0;
      render();
      return;
    }
    if (b.hasAttribute("data-point")) return selectPoint(+b.dataset.point);
    if (action && curveAction(action) !== false) return;
  }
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
    if (changingProfile || !data?.oemModes?.includes(id) || b.getAttribute("aria-pressed") === "true") return;
    changingProfile = true;
    send("oem:" + id);
  } else if (b.dataset.profile) {
    const id = b.dataset.profile;
    if (changingProfile || !data?.profiles?.includes(id) || data.profile === id) return;
    changingProfile = true;
    pendingProfileLog = { before: data.profile, target: id };
    log(
      `${t("linux")}: ${data.profile ?? t("none")} → ${id}`,
      "INFO",
      "performance.profile",
    );
    document.querySelectorAll("[data-profile]").forEach((el) => (el.disabled = true));
    send("profile:" + id);
    return;
  }
  if (toggle || key) {
    const keyboard = e.detail === 0;
    if (toggle) change(toggle, !(prefs[toggle] ?? state[toggle]), false);
    else change(key, value);
    if (keyboard)
      $(toggle ? `[data-toggle="${toggle}"]` : `[data-key="${key}"][data-value="${value}"]`)?.focus();
    return;
  }
  switch (action) {
    case "readSerial":
      if (serialBusy) return;
      serialBusy = true;
      b.disabled = true;
      b.textContent = t("loading");
      send("serial:read");
      break;
    case "turbo": {
      if (turboBusy || !data?.turbo || !["writable", "authorize"].includes(data.turbo.access)) return;
      const region = b.closest("[data-live]");
      if (region) region._last = null;
      turboBusy = true;
      b.disabled = true;
      send("turbo:" + JSON.stringify([data.turbo.enabled, !data.turbo.enabled]));
      break;
    }
    case "win":
      if (winBusy || !data?.win?.writable) return;
      winBusy = true;
      b.disabled = true;
      send("win:" + data.win.locked);
      break;
    case "mic":
    case "camera":
    case "fnLock":
    case "cpuMenu":
    case "setup":
      if (quickBusy || data?.[action] == null) return;
      if (action === "camera" && !data.camera.writable) return;
      if (action === "fnLock" && !data.fnLock.writable) return;
      if (action === "cpuMenu" && !data.mux?.writable) return;
      quickBusy = true;
      b.disabled = true;
      send(action + ":" + JSON.stringify(action === "camera" ? [data.camera.token,data.camera.enabled] :
        action === "fnLock" ? data.fnLock.locked : data[action]));
      break;
    case "touchpad":
      if (padBusy || !data?.pad?.writable) return;
      padBusy = true;
      b.disabled = true;
      send("touchpad:" + JSON.stringify([data.pad.token, data.pad.enabled]));
      break;
    case "applyKeyboard":
      if (page !== "light" || !data?.keyboard?.writable || keyboardBusy || b.disabled) return;
      keyboardBusy = true;
      keyboardTarget = keyboardDraft();
      b.disabled = true;
      send("keyboard:" + data.keyboard.token + keyboardTarget);
      break;
    case "min":
    case "max":
    case "close":
    case "github":
      log(t(action), "INFO", "window");
      send(action);
      break;
    case "back":
      back();
      break;
    case "clear":
      logHistory.length = 0;
      events.length = 0;
      logFilter = { level: "all", component: "", query: "" };
      showLog();
      break;
    case "saveReport":
      if (page === "report" && reportSnapshot) send("export:" + reportSnapshot);
      break;
    case "diagnosticsExport":
      send("diagnosticsExport");
      break;
    case "copy":
      send("copy:" + (page === "report"
        ? reportSnapshot
        : `${allEvents().join("\n")}\n\n${t("report")}\n${reportText()}`));
      notify("copied");
      break;
    case "reset":
      if (page === "light" && data?.keyboard) {
        readKeyboard();
        render();
        break;
      }
      state.color = sample.color;
      log(`${t(page)}: ${t("reset")}`, "DEMO");
      render();
      break;
    default:
      if (action) go(action);
  }
});
document.addEventListener("input", (e) => {
  if (e.target.id === "curvePicker") return selectPoint(+e.target.value);
  if (e.target.id === "logComponent" || e.target.id === "logSearch") {
    logFilter[e.target.id === "logComponent" ? "component" : "query"] = e.target.value;
    showLog();
    return;
  }
  const el = e.target,
    k = el.dataset.key;
  if (el.closest(".curveFields")) {
    el.closest(".curveFields").classList.add("edited");
    syncCurve();
    return;
  }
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
    if (k === "intensity" && data?.keyboard) {
      state.keyboard = state.intensity > 0;
      $('[data-toggle="keyboard"]').setAttribute("aria-checked", state.keyboard);
    }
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
  if (e.target.id === "logLevel") {
    logFilter.level = e.target.value;
    showLog();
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
  else if (el.dataset.key) change(el.dataset.key, el.value, el.dataset.key === "lang");
});
function logPoint(b) {
  log(`${t("curve")} · ${t(channel)} · ${b.getAttribute("aria-label")} → ${b.getAttribute("aria-valuenow")}%`);
}
main.onpointerdown = (e) => {
  const b = e.target.closest("[data-point]");
  if (!b) return;
  selectPoint(+b.dataset.point);
  const {up,duty} = levels()[selected];
  b.setPointerCapture(e.pointerId);
  b.onpointermove = (ev) => {
    const rect = b.parentElement.getBoundingClientRect();
    pointValue(b, duty + (e.clientY-ev.clientY)*100/rect.height,
      up + (ev.clientX-e.clientX)*b.parentElement.dataset.max/rect.width);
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
  if (e.target.matches("[data-point]") && ["ArrowUp", "ArrowDown","ArrowLeft","ArrowRight"].includes(e.key)) {
    e.preventDefault();
    const p = levels()[+e.target.dataset.point];
    pointValue(e.target, p.duty + (e.key === "ArrowUp") - (e.key === "ArrowDown"),
      p.up + (e.key === "ArrowRight") - (e.key === "ArrowLeft"));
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
