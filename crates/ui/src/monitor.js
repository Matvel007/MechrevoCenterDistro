"use strict";
let data = null;
let historyPoints = [];
let expiry;
let fanBoostState = null;
let revealedSerial = null;
let serialBusy = false;
let turboBusy = false;
const fmt = (v, digits = 1) => v.toLocaleString(prefs.lang, { maximumFractionDigits: digits });
const percent = (v) => (v == null ? t("none") : `${fmt(v)}%`);
const temperature = (v) => (v == null ? t("none") : `${fmt(v)} °C`);
const size = (v) => (v == null ? t("none") : t("gib", fmt(v / 2 ** 30)));
const text = (v) => esc(v || t("none"));
const batteries = () => data?.power.batteries ?? [];
const gpus = () => data?.gpus ?? [];
const gpu = () =>
  gpus().find((g) => g.temp != null) ??
  gpus().find((g) => g.load != null) ??
  gpus().find((g) => g.sleeping) ??
  gpus().find((g) => !g.sleeping) ??
  gpus()[0];
const gpuTemp = () => gpu()?.temp ?? (gpus().length ? data?.controller_gpu_temp : null);
const sourceName = () => (data?.power.online == null ? t("none") : t(data.power.online ? "ac" : "dc"));
const profileName = () =>
  ({ "power-saver": t("eco"), balanced: t("balanced"), performance: t("perf") })[data?.profile] ??
  text(data?.profile);
const hz = () => (data?.hz ? t("hz", fmt(data.hz, 2)) : t("none"));
function telemetry() {
  const gauge = (key, value, unit, graphic) =>
    `<div class="gauge"><div><b>${key}</b><strong>${value == null ? "—" : `${value}<em>${unit}</em>`}</strong></div>${graphic}</div>`;
  const temp = (name, v, i) =>
    gauge(
      name,
      v == null ? null : fmt(v, 0),
      "°C",
      `<div class="spark">${chart(i, true)}</div>`,
    );
  const used = data?.used_bytes,
    total = data?.total_bytes,
    pack = batteries()[0];
  // Keep the sweep in phase when a sensor refresh replaces the footer.
  const charging = pack?.status === "Charging" && pack.percent != null && pack.percent < 100
    && data.power.online !== false;
  const sweep = charging ? `data-charging style="--phase:-${performance.now() % 1800}ms"` : "";
  return (
    temp("CPU", data?.cpu_temp, 0) +
    temp(gpu()?.temp == null && gpuTemp() != null ? `<span title="${t("gpuController")}">GPU · EC</span>` : "GPU", gpuTemp(), 1) +
    gauge(
      t("ram"),
      used == null ? null : fmt(used / 2 ** 30),
      t("gib", "").trim(),
      used != null && total ? bars((100 * used) / total) : "",
    ) +
    gauge(
      sourceName(),
      pack?.percent,
      "%",
      pack?.percent != null ? `<div class="battery" ${sweep}>${bars(pack.percent)}</div>` : "",
    )
  );
}
function identity() {
  const brand = data?.vendor ?? app.identity?.vendor;
  const model = data?.model ?? app.identity?.model;
  const title = model || brand || t("none");
  const cpu = data?.cpu ?? app.identity?.cpu;
  const cachedGpu = app.identity?.gpus?.find((g) => g?.name)?.name;
  const parts = [cpu?.replace(/\((R|TM)\)/gi, ""), (gpu()?.name ?? cachedGpu)?.replace(/\s+Corporation\b/i, "")]
    .filter(Boolean)
    .join("　/　");
  const cut = title.indexOf(" ");
  const display =
    cut > 0 ? text(title.slice(0, cut)) + `<span>${text(title.slice(cut))}</span>` : text(title);
  return `<b>${text(model && brand ? brand : t("laptop"))}</b><h1>${display}</h1><p>${text(parts)}</p>`;
}
function details() {
  const diskText = (data?.disks ?? []).map((disk) =>
    `${disk.model || disk.name} · ${size(disk.bytes)}`).join(" · ");
  return {
    model: [data?.vendor, data?.model].filter(Boolean).join(" ") || t("none"),
    serial: revealedSerial,
    cpu: data?.cpu,
    threads: data?.threads?.toString(),
    cards: gpus()
      .map((g) => g.name)
      .join(" · "),
    memory: size(data?.total_bytes),
    disks: diskText || t("none"),
    os: data?.os,
    kernel: data?.kernel,
    bios: data?.bios,
  };
}
function serialRow(value) {
  if (value != null) return row("serial", `<b>${text(value)}</b>`);
  const label = t("serialShow");
  return row(
    "serial",
    `<button class="secondary" data-action="readSerial" aria-label="${label}" title="${label}" ${serialBusy ? "disabled" : ""}>${serialBusy ? t("loading") : label}${icon("arrow")}</button>`,
  );
}
function serialDone(result) {
  serialBusy = false;
  if (result?.ok && typeof result.serial === "string") {
    revealedSerial = result.serial;
    notify("serialLoaded");
    log(t("serialLoaded"), "INFO", "system.serial");
  } else {
    const reasons = ["denied", "serialNotSet", "serialUnavailable", "serialFailed"];
    const key = reasons.includes(result?.reason) ? result.reason : "serialFailed";
    notify(key);
    log(t(key), "ERROR", "system.serial");
  }
  const region = document.querySelector('[data-live="hardware"]');
  if (region) {
    region._last = null;
    updateLive(region, regions.hardware());
  }
}
function hardware() {
  return (
    Object.entries(details())
      .filter(([k]) => k !== "cards" || gpus().length <= 1)
      .map(([key, v]) => key === "serial" ? serialRow(v) : row(key, `<b>${text(v)}</b>`))
      .join("") +
    (gpus().length > 1
      ? gpus()
          .map((g) =>
            line(
              `<div>${text(g.name)}</div>`,
              `<b>${g.sleeping ? t("sleeping") : [g.temp != null ? temperature(g.temp) : null, g.load != null ? percent(g.load) : null].filter(Boolean).join(" · ") || t("none")}</b>`,
              "row",
            ),
          )
          .join("")
      : "")
  );
}
function lightingZones() {
  const zones = data?.lighting ?? [];
  const k = data?.keyboard;
  const ec = k ? line(`<div>${t("keyboard")} · ${t("lightRgb")} · EC<p>${t(k.writable ? "writable" : "readOnly")}</p></div>`,
    `<strong class="accent">${t(k.token.endsWith("01") ? "spectrum" : "static")} · ${percent(parseInt(k.token.slice(6,8),16)*25)}</strong>`, "row") : "";
  return h("lightingZones") + ec + (zones.length || k ? zones.map(z => {
    const f = data.features.find(f => f.operation === z.kind && f.device === z.device);
    const level = f?.percent == null ? "" : ` · ${percent(f.percent)}`;
    return line(`<div>${t(z.kind)} · ${t(z.color)}<p>${text(z.device)}</p></div>`,
      `<span>${t(f?.access ?? "unknown")}${level}</span>`, "row");
  }).join("") : `<p>${t(data ? "noLightingZones" : "loading")}</p>`);
}
const rpmText = f => f.rpm == null ? t("none") : t("rpm", fmt(f.rpm, 0));
function fanReading(id, value) {
  const fan = data?.fans?.find(f => String(f.inou_channel) === id);
  return fan
    ? line(t("fanNumber", id), `<strong class="accent">${rpmText(fan)}</strong> · ${percent(value)}`, "tach")
    : line(t("pwmChannel", id), `<strong class="accent">${percent(value)}</strong>`, "tach");
}
function fanRows() {
  const all = data?.fans ?? [];
  const fans = all.filter(f => !f.inou_channel || data?.pwm?.[f.inou_channel] == null);
  if (all.length && !fans.length) return "";
  return fans.length
    ? fans
        .map((f) =>
          line(
            `<div class="mini">${app.art.fan}${text(f.label)}</div>`,
            rpmText(f),
            "row",
          ),
        )
        .join("")
    : `<p>${t("noFans")}</p>`;
}
function statusName(v) {
  return t(
    { Charging: "filling", Discharging: "draining", Full: "batteryFull", "Not charging": "idleBattery" }[v] ??
      "none",
  );
}
const chargeAccess = (b, op) =>
  data?.features?.find((f) => f.device === b.id && f.operation === op)?.access ?? "unknown";
const chargeValue = (b, op) => (op === "charging" ? b.charge_mode : b[op]);
const hasChargeControls = () => batteries().some(b =>
  ["charging", "start", "end"].some(op => chargeValue(b, op) != null &&
    ["writable", "authorize"].includes(chargeAccess(b, op))));
function chargingRows(b, index) {
  const setting = (op) => {
    const value = chargeValue(b, op);
    const access = chargeAccess(b, op);
    const label =
      value == null
        ? t(access === "readOnly" ? "none" : access)
        : op === "charging"
          ? text(value)
          : percent(value);
    if (["writable", "authorize"].includes(access) && value != null)
      return row(
        op,
        `<button class="secondary" data-charge="${op}" data-pack="${index}" ${changingCharge ? "disabled" : ""}>${label}${icon("arrow")}</button>`,
        access === "authorize" ? "authorize" : undefined,
      );
    return row(op, `<span>${label}</span>`, value != null ? "readOnly" : undefined);
  };
  const noLimits = ["start", "end"].every((op) => chargeAccess(b, op) === "unknown" && b[op] == null);
  return (
    setting("charging") +
    (b.charge_type && !b.charge_mode ? row("chargeType", text(b.charge_type)) : "") +
    (b.behaviour ? row("chargeBehaviour", text(b.behaviour)) : "") +
    (noLimits
      ? `<p>${t("noThreshold")}</p>${lockedToggle("start")}${lockedToggle("end")}`
      : setting("start") + setting("end"))
  );
}
function powerView() {
  if (batteryTab === "linuxTab") {
    const choices = data?.profiles ?? [];
    const picker = id => choices.includes(prefs[id])
      ? select(id, choices)
      : select(id, [prefs[id], ...choices], !choices.length) +
        `<p>${t("profileUnavailable", valueText(id, prefs[id]))}</p>`;
    return grid(
      panel(h("linux") + `<div class="profileCards">${profileCards()}</div>`),
      panel(h("autoProfiles") + row("power", sourceName()) +
        toggle("autoProfiles", "automationInfo") + picker("acProfile") + picker("batteryProfile") +
        `<p>${t("manualPriority")}</p>`),
    );
  }
  const packs = batteries().map((b, index) => {
    const capacity = (v) => (v == null ? t("none") : t(b.unit, fmt(v, 2)));
    const level = b.percent == null ? t("none") : `${b.percent}%`;
    return grid(
      panel(
        `<b class="accent">${t("charge")} · ${text(b.id)}</b>` +
          line(`<strong class="charge">${level}</strong>`, `<div class="symbol">${tileIcons.power}</div>`) +
          (b.percent == null ? "" : bars(b.percent)) +
          row("health", statusName(b.status)) +
          row("power", sourceName()) +
          row("wear", percent(b.wear)) +
          row("draw", b.watts == null ? t("none") : t("watts", fmt(b.watts, 2))),
      ),
      panel(
        h("battery") +
          (batteryTab === "charging"
            ? chargingRows(b, index)
            : row("actual", capacity(b.full)) +
              row("design", capacity(b.design)) +
              row("voltage", b.volts == null ? t("none") : t("volts", fmt(b.volts, 2))) +
              row("cycles", b.cycles ?? t("none")) +
              line(`<button class="primary" data-tab="battery:linuxTab">${t("linux")}</button>`, `<span>${profileName()}</span>`)),
      ),
    );
  });
  return (
    packs.join("") ||
    panel(
      `<p>${t(data ? "noBattery" : "loading")}</p>` +
        row("power", sourceName()) +
        `<button class="primary" data-tab="battery:linuxTab">${t("linux")}</button>`,
    )
  );
}
function loadView() {
  return (
    line(
      `<strong class="metric">${percent(data?.cpu_load)}</strong>`,
      `<span class="accent">${t("minute")}</span>`,
    ) +
    `<div class="plot">${[0, 25, 50, 75, 100].map((v) => `<span style="bottom:${v}%">${v}</span>`).join("")}${chart(0)}</div>`
  );
}
function cpuView() {
  return (
    `<b class="accent">${t("cpu")}</b><h2>${text(data?.cpu)}</h2>` +
    row("temperature", temperature(data?.cpu_temp)) +
    row("load", percent(data?.cpu_load)) +
    row("cores", data?.cores ?? t("none")) +
    row("threads", data?.threads ?? t("none"))
  );
}
function gpuView() {
  return (
    gpus()
      .map(
        (g) =>
          `<h2>${text(g.name)}</h2>` +
          (g.sleeping
            ? `<p>${t("sleeping")}</p>`
            : row("temperature", temperature(g.temp)) +
              row("load", percent(g.load)) +
              row("vram", size(g.vram))),
      )
      .join("") || `<p>${t("none")}</p>`
  );
}
// Refresh only measurement regions. Preserve focus, controls and in-progress drags.
const regions = {
  backlights: () =>
    data?.panel
      ? ""
      : (data?.features ?? [])
          .filter((f) => f.operation === "brightness")
          .map((f) => line(text(f.device), percent(f.percent), "row"))
          .join(""),
  identity,
  telemetry,
  hardware,
  powerView,
  loadView,
  cpuView,
  gpuView,
  fanRows,
  lightingZones,
  turbo: () => {
    const state = data?.turbo;
    const enabled = state?.enabled === true;
    const canChange = !!state && ["writable", "authorize"].includes(state.access);
    const hint = !state
      ? t("turboUnavailable")
      : canChange
        ? t(enabled ? "turboEnabled" : "turboDisabled")
        : t(state.access === "readOnly" ? "turboReadOnly" : "turboUnavailable");
    const control = `<button role="switch" aria-label="${t("turboDisable")}" aria-checked="${state ? !enabled : false}" data-action="turbo" ${turboBusy || !canChange ? "disabled" : ""}></button>`;
    return line(`<div>${t("turboDisable")}<p>${hint}</p></div>`, control, "row");
  },
  fanBoost: () => {
    const reported = data?.fanStatus?.match(/\bboost=(on|off)\b/)?.[1];
    if (reported) fanBoostState = reported;
    const state = reported ?? fanBoostState;
    if (!fanWriteEnabled() || !state) return lockedToggle("boost", "boostUnavailable");
    return row("boost", `<button role="switch" aria-label="${t("boost")}" aria-checked="${state === "on"}" data-action="fanBoost"></button>`, "boostInfo");
  },
  fanControl: () => {
    const controls = data?.fan_controls?.length
      ? data.fan_controls.map(({label,mode}) =>
          line(text(label), `<strong>${t(mode)}</strong>`, "row")).join("")
      : "";
    if (!data?.fanStatus) {
      return data?.fan_controls?.length ? controls : `<p>${t("fanControlUnknown")}</p>`;
    }
    const active = data.fanStatus.includes("boost=on") ? "boostActive" :
      fanCustomActive() ? "fanCustomActive" : "fanAutoActive";
    const state = `<p>${t(active)}</p>` + (fanCustomActive()
      ? btn("restoreCurve", t("restoreFactory"), "secondary")
      : fanWriteEnabled() ? "" : `<p>${t("fanWriteUnverified")}</p>`);
    return `<p>${t("fanControllerDetected")}</p>${state}${controls}`;
  },
  fanRestore: () =>
    fanCustomActive()
      ? btn("restoreCurve", t("restoreFactory"), "secondary")
      : "",
  currentPwm: () => Object.entries(data?.pwm ?? {}).map(([id, value]) => fanReading(id, value)).join(""),
  pwmRows: () => Object.entries(data?.pwm ?? {}).map(([id, value]) =>
    line(fanReading(id, value),
      `<div class="spark" style="height:46px">${chart(id, true, "pwm")}</div>`, "row")).join(""),
  hz,
  muxControls: () => muxControls(),
  panelGpu: () => {
    const active = gpus().filter(g => g.drives_panel);
    return `<p>${t("panelGpu")} <strong class="accent">${active.length === 1 ? text(active[0].name) : t("none")}</strong></p>`;
  },
  profileName,
  fnLock: () => data?.fnLock?.writable
    ? quickToggle("fnLock", "fnKeyLock", data.fnLock.locked, t("fnHint"))
    : lockedToggle("fnKeyLock", data?.fnLock ? "readOnly" : data && data.fnLock === undefined ? "loading" : "keyPending"),
  cpuMenu: () => typeof data?.cpuMenu === "boolean" && data.mux?.writable
    ? quickToggle("cpuMenu", "cpuMenu", data.cpuMenu, t("menuHint"))
    : lockedToggle("cpuMenu", typeof data?.cpuMenu === "boolean" ? "muxReadOnly" : "biosPending"),
  win: () => data?.win
    ? row("winKeyLock", `<button role="switch" aria-label="${t("winKeyLock")}" aria-checked="${data.win.locked}" data-action="win" ${winBusy || !data.win.writable ? "disabled" : ""}></button>`,
      data.win.writable ? "winHint" : "readOnly")
    : lockedToggle("winKeyLock", data && data.win === undefined ? "loading" : "winUnavailable"),
  camera: () => data?.camera?.writable
    ? quickToggle("camera", "camera", data.camera.enabled, t("cameraSoftware"))
    : lockedToggle("camera", data?.camera ? "cameraHelper" : data && data.camera === undefined ? "loading" : "cameraPending"),
  mic: () => data?.mic ? quickToggle("mic", "micMute", data.mic.muted,
      `${text(data.mic.label)} · ${t("micSoftware")}`) : lockedToggle("micMute", data && data.mic === undefined ? "loading" : "micUnavailable"),
  setup: () => row("bios", `<b>${text(data?.bios || t("none"))}</b>`) +
    (typeof data?.setup === "boolean"
      ? quickToggle("setup", "setupNext", data.setup, t(data.setup ? "setupCancel" : "setupHint"))
      : lockedToggle("setupNext", data && data.setup === undefined ? "loading" : "setupUnavailable")),
  pad: () => {
    const pad = data?.pad;
    if (!pad?.token) {
      const reason = data && pad === undefined ? "loading" : pad?.reason || "padUnavailable";
      return lockedToggle("lightTouchpad", reason);
    }
    return row("lightTouchpad", `<button role="switch" aria-label="${t("lightTouchpad")}" aria-checked="${pad.enabled}" data-action="touchpad" ${padBusy || !pad.writable ? "disabled" : ""}></button>`,
      pad.writable ? "padSoftware" : "readOnly");
  },
  oemCards: () => oemCards(),
};
const live = (id, cls = "") => `<div data-live="${id}" class="${cls}">${regions[id]()}</div>`;
const copyAttrs = (source, target) => {
  for (const attr of [...target.attributes]) target.removeAttribute(attr.name);
  for (const attr of source.attributes) target.setAttribute(attr.name, attr.value);
};
function morphNode(current, next) {
  if (current.nodeType !== next.nodeType || current.tagName !== next.tagName) {
    current.replaceWith(next);
    return;
  }
  if (current.nodeType !== Node.ELEMENT_NODE) {
    if (current.nodeValue !== next.nodeValue) current.nodeValue = next.nodeValue;
    return;
  }
  if (current.matches('[role="switch"]')) {
    const sameKind =
      current.dataset.action === next.dataset.action &&
      current.dataset.toggle === next.dataset.toggle;
    if (sameKind) copyAttrs(next, current);
    else current.replaceWith(next);
    return;
  }
  copyAttrs(next, current);
  const oldNodes = [...current.childNodes], newNodes = [...next.childNodes];
  for (let i = 0; i < Math.max(oldNodes.length, newNodes.length); i++) {
    if (!newNodes[i]) oldNodes[i].remove();
    else if (!oldNodes[i]) current.append(newNodes[i]);
    else morphNode(oldNodes[i], newNodes[i]);
  }
}
// Replace a live region only when its markup really changed. If a switch is
// still present, morph the surrounding markup and update that button in place
// so its CSS transition can run instead of snapping a new node in.
function updateLive(el, content) {
  if (el._last === content) return false;
  const template = document.createElement("template");
  template.innerHTML = content;
  const oldSwitches = el.querySelectorAll('[role="switch"]').length;
  const newSwitches = template.content.querySelectorAll('[role="switch"]').length;
  if (oldSwitches > 0 && oldSwitches === newSwitches) {
    const oldNodes = [...el.childNodes], newNodes = [...template.content.childNodes];
    for (let i = 0; i < Math.max(oldNodes.length, newNodes.length); i++) {
      if (!newNodes[i]) oldNodes[i].remove();
      else if (!oldNodes[i]) el.append(newNodes[i]);
      else morphNode(oldNodes[i], newNodes[i]);
    }
    el._last = content;
    return false;
  }
  el.innerHTML = content;
  el._last = content;
  return true;
}
function logPowerSnapshot(resumed) {
  const keyboard = data.keyboard?.token;
  const light = keyboard
    ? `${t(keyboard.endsWith("01") ? "spectrum" : "static")} ${percent(parseInt(keyboard.slice(6, 8), 16) * 25)}`
    : t("none");
  log([
    `${t(resumed ? "resumed" : "power")}: ${sourceName()}`,
    `${t("cpu")}: ${temperature(data.cpu_temp)}`,
    `${t("gpu")}: ${temperature(gpuTemp())}`,
    `${t("fans")}: ${(data.fans ?? []).map(rpmText).join(" / ") || t("none")}`,
    `${t("keyboard")}: ${light}`,
    `${t("rate")}: ${hz()}`,
    `${t("linux")}: ${profileName()}`,
  ].join(" · "));
}
function measure(next, resumed = false) {
  clearTimeout(expiry);
  const changed = next?.power.online != null && next.power.online !== lastOnline;
  const previous = gpu()?.id;
  const keyboardChanged = data?.keyboard?.token !== next?.keyboard?.token ||
    data?.keyboard?.writable !== next?.keyboard?.writable;
  const hadChargeControls = hasChargeControls();
  data = next;
  if (next && pendingPage) {
    const target = pendingPage;
    pendingPage = null;
    page = target;
    render();
    main.scrollTop = 0;
  }
  if (data && (resumed || changed)) logPowerSnapshot(resumed);
  if (page === "power" && hadChargeControls !== hasChargeControls()) {
    if (!hasChargeControls()) $("#chargeDialog")?.close();
    render();
  }
  // A tab change may have arrived while the previous sample was in flight.
  if (next && !document.hidden && (($('[data-live="mic"]') && next.mic === undefined) ||
      ($('[data-live="setup"]') && next.setup === undefined))) send("sample");
  if (keyboardChanged && page === "light") {
    readKeyboard();
    render();
  }
  followCurve();
  if (page === "curve") syncCurve();
  if (next) automation(next);
  syncBrightness();
  const now = Date.now();
  if (resumed || !data || previous !== gpu()?.id || now - historyPoints.at(-1)?.time > 12000) historyPoints = [];
  if (data) {
    historyPoints.push({ time: now, load: [data.cpu_load, gpu()?.load], pwm: data.pwm, mode: data.oemMode, online: data.power.online });
    historyPoints = historyPoints.filter((p) => p.time >= now - 60000);
    expiry = setTimeout(() => send("sample"), Math.max(8000, prefs.interval * 3000));
  }
  for (const el of document.querySelectorAll("[data-live]")) {
    const replaced = updateLive(el, regions[el.dataset.live]());
    if (replaced && el.dataset.live === "identity") {
      for (const child of el.querySelectorAll("h1,p")) child.title = child.textContent;
      fitDashboard();
    }
  }
}
