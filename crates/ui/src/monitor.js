"use strict";
let data = null;
let historyPoints = [];
let expiry;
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
  const brand = data?.vendor;
  const model = data?.model;
  const title = model || brand || t("none");
  const parts = [data?.cpu?.replace(/\((R|TM)\)/gi, ""), gpu()?.name.replace(/\s+Corporation\b/i, "")]
    .filter(Boolean)
    .join("　/　");
  const cut = title.indexOf(" ");
  const display =
    cut > 0 ? text(title.slice(0, cut)) + `<span>${text(title.slice(cut))}</span>` : text(title);
  return `<b>${text(model && brand ? brand : t("laptop"))}</b><h1>${display}</h1><p>${text(parts)}</p>`;
}
function details() {
  return {
    model: [data?.vendor, data?.model].filter(Boolean).join(" ") || t("none"),
    cpu: data?.cpu,
    threads: data?.threads?.toString(),
    cards: gpus()
      .map((g) => g.name)
      .join(" · "),
    memory: size(data?.total_bytes),
    os: data?.os,
    kernel: data?.kernel,
    bios: data?.bios,
  };
}
function metric(k, v, side, ratio) {
  return panel(
    t(k) +
      line(`<strong class="metric">${v}</strong>`, `<span>${side}</span>`) +
      (ratio == null ? '<div class="bar missing"></div>' : bars(ratio)),
  );
}
function systemMeters() {
  const used = data?.used_bytes,
    total = data?.total_bytes;
  return grid(
    metric("cpu", percent(data?.cpu_load), temperature(data?.cpu_temp), data?.cpu_load),
    metric(
      "gpu",
      gpu()?.sleeping ? t("sleeping") : percent(gpu()?.load),
      temperature(gpuTemp()),
      gpu()?.load,
    ),
    metric("memory", size(used), size(total), used != null && total ? (100 * used) / total : null),
  );
}
function hardware() {
  return (
    Object.entries(details())
      .filter(([k]) => k !== "cards" || gpus().length <= 1)
      .map(([key, v]) => row(key, `<b>${text(v)}</b>`))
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
function capabilities() {
  const list = [
    ["monitor", data?.used_bytes != null || data?.cpu_temp != null],
    ["fanSensors", data?.fans.some((f) => f.rpm != null)],
  ].map(([key, yes]) =>
    row(key, `<span class="${yes ? "accent" : ""}">${t(yes ? "readOnly" : "unknown")}</span>`),
  );
  list.push(
    row("rate", btn("display", hz(), "secondary")),
    row(
      "linux",
      data?.profiles?.length
        ? btn("mode", t("mode"), "secondary")
        : t(data?.profile ? "readOnly" : "unknown"),
    ),
  );
  for (const key of ["brightness", "keyboard", "start", "end", "charging", "platform"]) {
    if (key === "brightness" && data?.panel) {
      list.push(row(key, btn("display", t("display"), "secondary")));
      continue;
    }
    const features = (data?.features ?? []).filter((f) => f.operation === key);
    if (!features.length && key === "platform") continue;
    const title = key === "keyboard" ? "keyboardLight" : key;
    if (!features.length) list.push(row(title, `<span>${t("unknown")}</span>`));
    for (const f of features)
      list.push(
        line(
          `<div>${t(title)}<p>${text(f.device)}${f.percent == null ? "" : " · " + percent(f.percent)}</p></div>`,
          `<span class="${f.access === "readOnly" ? "accent" : ""}">${t(f.access)}</span>`,
          "row",
        ),
      );
  }
  return grid(
    panel(h("caps") + list.slice(0, 4).join("") + btn("report", t("report"), "primary")),
    panel(h("constraints") + list.slice(4).join("") + `<p>${t("accessInfo")}</p>`),
  );
}
function lightingZones() {
  const zones = data?.lighting ?? [];
  return h("lightingZones") + (zones.length ? zones.map(z => {
    const f = data.features.find(f => f.operation === z.kind && f.device === z.device);
    const level = f?.percent == null ? "" : ` · ${percent(f.percent)}`;
    return line(`<div>${t(z.kind)} · ${t(z.color)}<p>${text(z.device)}</p></div>`,
      `<span>${t(f?.access ?? "unknown")}${level}</span>`, "row");
  }).join("") : `<p>${t(data ? "noLightingZones" : "loading")}</p>`);
}
function fanRows() {
  const fans = data?.fans ?? [];
  return fans.length
    ? fans
        .map((f) =>
          line(
            `<div class="mini">${app.art.fan}${text(f.label)}</div>`,
            f.rpm == null ? t("none") : t("rpm", fmt(f.rpm)),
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
  if (batteryTab === "powerFeatures")
    return panel(
      h("powerFeatures") +
        lockedToggle("hibernationUsb") +
        lockedToggle("acRecover") +
        lockedToggle("highPerformancePower"),
    );
  const packs = batteries().map((b, index) => {
    const capacity = (v) => (v == null ? t("none") : t(b.unit, fmt(v, 2)));
    const level = b.percent == null ? t("none") : `${b.percent}%`;
    return grid(
      panel(
        `<b class="accent">${t("charge")} · ${text(b.id)}</b>` +
          line(`<strong class="charge">${level}</strong>`, `<div class="symbol">${tileIcons[2]}</div>`) +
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
              line(btn("mode", t("linux"), "primary"), `<span>${profileName()}</span>`)),
      ),
    );
  });
  return (
    packs.join("") ||
    panel(
      `<p>${t(data ? "noBattery" : "loading")}</p>` +
        row("power", sourceName()) +
        btn("mode", t("linux"), "primary"),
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
  profileCards: () => profileCards(),
  identity,
  telemetry,
  hardware,
  capabilities,
  systemMeters,
  powerView,
  loadView,
  cpuView,
  gpuView,
  fanRows,
  lightingZones,
  fanControl: () => {
    const controls = data?.fan_controls?.length
      ? data.fan_controls.map(({label,mode}) =>
          line(text(label), `<strong>${t(mode)}</strong>`, "row")).join("")
      : "";
    if (!data?.fanStatus) {
      return data?.fan_controls?.length ? controls : `<p>${t("fanControlUnknown")}</p>`;
    }
    const state = fanCustomActive()
      ? `<p>${t("fanCustomActive")}</p>${btn("restoreCurve", t("restoreFactory"), "secondary")}`
      : `<p>${t("fanAutoActive")}</p>${fanWriteEnabled() ? "" : `<p>${t("fanWriteUnverified")}</p>`}`;
    return `<p>${t("fanControllerDetected")}</p>${state}${controls}`;
  },
  currentPwm: () => Object.entries(data?.pwm ?? {}).map(([id, value]) =>
    line(`<span>${t("pwmChannel", id)}</span>`, `<strong class="accent">${percent(value)}</strong>`)).join(""),
  pwmRows: () => Object.entries(data?.pwm ?? {}).map(([id, value]) =>
    line(`<span>${t("pwmChannel", id)} · ${percent(value)}</span>`,
      `<div class="spark" style="height:46px">${chart(id, true, "pwm")}</div>`, "row")).join(""),
  curveMode: () => curveMode(),
  hz,
  profileName,
  oemCards: () => oemCards(),
};
const live = (id, cls = "") => `<div data-live="${id}" class="${cls}">${regions[id]()}</div>`;
function measure(next) {
  clearTimeout(expiry);
  if (data?.power.online !== next?.power.online && next)
    log(t("power") + ": " + (next.power.online == null ? t("none") : t(next.power.online ? "ac" : "dc")));
  const previous = gpu()?.id;
  const previousOnline = data?.power?.online;
  data = next;
  followCurve();
  if (page === "curve") {
    const restore = $("#curveRestore");
    if (restore) restore.innerHTML = fanCustomActive() && data?.fanStatus
      ? btn("restoreCurve", t("restoreFactory"), "secondary") : "";
    syncCurve();
  }
  if (next) automation(next, previousOnline);
  syncBrightness();
  const now = Date.now();
  if (!data || previous !== gpu()?.id || now - historyPoints.at(-1)?.time > 12000) historyPoints = [];
  if (data) {
    historyPoints.push({ time: now, load: [data.cpu_load, gpu()?.load], pwm: data.pwm, mode: data.oemMode, online: data.power.online });
    historyPoints = historyPoints.filter((p) => p.time >= now - 60000);
    expiry = setTimeout(() => measure(null), Math.max(8000, prefs.interval * 3000));
  }
  for (const el of document.querySelectorAll("[data-live]")) {
    const content = regions[el.dataset.live]();
    if (el._last !== content) {
      el.innerHTML = content;
      if (el.dataset.live === "identity") {
        for (const child of el.querySelectorAll("h1,p")) child.title = child.textContent;
        fitDashboard();
      }
      el._last = content;
    }
  }
}
