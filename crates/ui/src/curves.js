"use strict";
// Drafts are separate from device state, including when a factory file is opened.
const freshCurve = () => ({ version: 1, source: "", cpu: [], gpu: [] });
const cloneCurve = (value) => JSON.parse(JSON.stringify(value));
const fanWriteEnabled = () => !!data?.fanStatus?.includes("write=enabled");
let boostPending = false;
// Never rebuild the switch while a boost command is running: a fresh node
// replays the CSS keyframes and the knob visibly bounces.
function boostDone(ok) {
  boostPending = false;
  const button = $('[data-action="fanBoost"]');
  if (button) button.disabled = false;
  if (!ok) {
    notify("boostFailed");
    log(t("boostFailed"), "ERROR");
  }
  send("sample");
}
const fanCustomActive = () => {
  const status = data?.fanStatus || "";
  return fanWriteEnabled() && /\bsplit=true\b/.test(status) && /\benabled=true\b/.test(status);
};
// Legacy curves.json remains selectable, but never overrides the startup mode.
let savedCurve = freshCurve();
let draft = cloneCurve(savedCurve);
let channel = "cpu";
let selected = 0, pendingCurve = null, pendingApply = null;
const levels = () => draft[channel];
const dirtyCurve = () => JSON.stringify(savedCurve) !== JSON.stringify(draft);
let curvePreset = "auto", loadedMode = null;
const editingCurve = () => dirtyCurve() || !!$(".curveFields.edited") || !!pendingCurve || !!pendingApply;
function presetButtons() {
  const choices = [["auto",t("presetAuto")], ...Object.entries(app.templates).map(([id,d]) => [id,d.source])];
  choices.push(["local",t("curveDraft")]);
  return `<div class="segments curvePresets" role="group" aria-label="${t("curvePresets")}">${choices.map(([id,name]) =>
    `<button data-preset="${id}" aria-pressed="${curvePreset === id}">${esc(name)}</button>`).join("")}</div>`;
}
function followCurve(force = false) {
  const mode = data?.oemMode ?? null;
  const followsMode = curvePreset === "auto" || (curvePreset === "local" && !app.curves);
  if (!force && (!followsMode || loadedMode === mode || editingCurve())) return;
  loadedMode = mode;
  savedCurve = (followsMode ? app.templates[mode] : curvePreset === "local" ? app.curves : app.templates[curvePreset]) || freshCurve();
  draft = cloneCurve(savedCurve);
  selected = 0;
  if (!levels().length) channel = draft.cpu.length || !draft.gpu.length ? "cpu" : "gpu";
  if (page === "curve") render();
}

function importCurve(value) {
  if (!value) return notify("curveInvalid");
  if (dirtyCurve() || pendingCurve) return notify("curveUnsaved");
  curvePreset = "local";
  draft = value;
  selected = 0;
  channel = draft.cpu.length ? "cpu" : "gpu";
  render();
}
function curveSaved(ok) {
  if (ok && pendingCurve) {
    curvePreset = "local";
    savedCurve = pendingCurve;
    app.curves = savedCurve;
  }
  pendingCurve = null;
  if (ok !== null) {
    const key = ok ? "curveStored" : "saveError";
    log(t(key), ok ? "INFO" : "ERROR");
    notify(key);
  }
  if (page === "curve") {
    $(".curvePresets").outerHTML = presetButtons();
    syncCurve();
  }
}
function curveApplied(key) {
  const applied = pendingApply;
  pendingApply = null;
  if (key === "curveApplied" && applied) {
    savedCurve = cloneCurve(applied);
    app.curves = cloneCurve(applied);
    if (JSON.stringify(draft) === JSON.stringify(applied)) curvePreset = "local";
  }
  log(t(key), key === "curveApplied" ? "INFO" : "ERROR");
  notify(key);
  send("sample");
  if (page === "curve") render();
}
function curveRestored(key) {
  log(t(key), key === "fanRestored" ? "INFO" : "ERROR");
  notify(key);
  send("sample");
  render();
}
function curveReady() {
  return draft.cpu.length === 16 && draft.gpu.length === 16;
}
function presetMode() {
  if (curvePreset === "local" || dirtyCurve() || $(".curveFields.edited")) return null;
  const id = curvePreset === "auto" ? loadedMode : curvePreset;
  return id && app.templates[id] ? id : null;
}
function syncCurve() {
  const graph = $(".graph");
  const point = levels()[selected];
  const guides = $(".curveGuides");
  guides.hidden = point?.up == null;
  if (!guides.hidden) {
    guides.style.width = `${point.up * 100 / graph.dataset.max}%`;
    guides.style.height = `${point.duty}%`;
  }
  const dirty = dirtyCurve() || !!$(".curveFields.edited");
  const apply = $('[data-action="applyCurve"]');
  const mode = presetMode();
  if (apply) {
    apply.disabled = changingProfile || !!pendingCurve || !!pendingApply ||
      (mode ? !data?.oemModes?.includes(mode) : !fanWriteEnabled() || !curveReady());
    apply.title = t(mode ? (apply.disabled ? "oemReadOnly" : "applyOemPreset") : "customMode");
  }
  $('[data-action="saveCurve"]').disabled = !!pendingCurve || !!pendingApply ||
    !(draft.cpu.length || draft.gpu.length);
  $('[data-action="openCurve"]').disabled = !!pendingCurve || !!pendingApply || dirty;
  document.querySelectorAll("[data-preset]").forEach(b => {
    b.disabled = dirty || !!pendingCurve || !!pendingApply;
    b.setAttribute("aria-pressed", !dirty && b.dataset.preset === curvePreset);
  });
  $("#curveStatus").textContent = t(dirty ? "curveUnsaved" : app.curves === false ? "curveInvalid" : curvePreset !== "local" && draft.source ? "curveStandard" : "localOnly");
}
function commitLevel() {
  const inputs = [...document.querySelectorAll(".curveFields input")];
  for (const el of inputs) {
    if (!el.validity.valid) {
      const details = el.closest("details");
      if (details) details.open = true;
      el.reportValidity();
      return false;
    }
  }
  const [up, duty, down] = inputs.map(el => el.value === "" ? null : el.valueAsNumber);
  levels()[selected] = { up, down, duty };
  return true;
}
function curveAction(action) {
  switch (action) {
    case "restoreCurve": send("restoreCurve"); return;
    case "openCurve": send("openCurve"); return;
    case "saveCurve":
      if ($(".curveFields.edited") && !commitLevel()) return;
      pendingCurve = cloneCurve(draft);
      render();
      send("saveCurve:" + JSON.stringify(pendingCurve));
      return;
    case "applyCurve":
      if (presetMode()) {
        changingProfile = true;
        send("oem:" + presetMode());
        syncCurve();
        return;
      }
      if ($(".curveFields.edited") && !commitLevel()) return;
      pendingApply = cloneCurve(draft);
      render();
      send("applyCurve:" + JSON.stringify(pendingApply));
      return;
    case "reset":
      if (curvePreset === "local") app.curves = null;
      else curvePreset = "auto";
      followCurve(true);
      return;
    case "removeLevel":
      levels().splice(selected, 1);
      selected = Math.max(0, selected - 1);
      break;
    case "setLevel": if (!commitLevel()) return; break;
    default: return false;
  }
  render();
}
// Sort only the drawing. Keep duplicate temperatures and missing values in the source.
function curvePath(max) {
  const points = levels().filter(p => p.up != null).sort((a,b) => a.up - b.up);
  if (!points.length) return ["",""];
  const x = p => p.up * 100 / max;
  const line = points.map(p => `${x(p)},${100-p.duty}`).join(" ");
  return [line, `${x(points[0])},100 ${line} ${x(points.at(-1))},100`];
}
const pointText = p => `${p.up ?? "—"} °C · ${p.duty}%`;
function graph() {
  const max = Math.ceil(Math.max(100,...levels().map(p => p.up ?? 0))/10)*10;
  const [path,fill] = curvePath(max);
  const dots = levels().map((p,i) => p.up == null ? "" :
    `<button role="slider" data-point="${i}" style="left:${p.up*100/max}%;bottom:${p.duty}%"
       aria-label="${p.up} °C" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${p.duty}"
       aria-orientation="vertical" class="${i === selected ? "chosen" : ""}"></button>`).join("");
  return `<div class="graph" data-max="${max}" style="--steps:10">
    <div class="curveGuides" aria-hidden="true" hidden></div>
    <div class="curveAxes">${t("curveUp")} →</div>
    ${Array.from({length:11}, (_,i) => `<em style="left:${i*10}%">${i*max/10}°</em>`).join("")}
    <svg viewBox="0 0 100 100" preserveAspectRatio="none">
    <defs><linearGradient id="shade" x2="0" y2="1"><stop stop-color="currentColor" stop-opacity=".28"/><stop offset="1" stop-color="currentColor" stop-opacity="0"/></linearGradient></defs>
    <polygon fill="url(#shade)" points="${fill}"/><polyline points="${path}" stroke="currentColor" fill="none" stroke-width="3" vector-effect="non-scaling-stroke"/></svg>
    ${[0,20,40,60,80,100].map(n => `<span style="bottom:${n}%">${n}%</span>`).join("")}
    ${dots || `<p class="curveEmpty">${t(levels().length ? "curveMissing" : Object.keys(app.templates).length ? "curveEmpty" : "curveNoPresets")}</p>`}</div>`;
}
function levelEditor() {
  const point = levels()[selected];
  if (!point) return "";
  const field = (key, value, max, required) =>
    `<div><label class="curveTerm" for="${key}">${t(key)}</label>
      <span role="tooltip" id="${key}Hint">${t(key+"Hint")}</span>
      <input id="${key}" aria-describedby="${key}Hint" type="number" step="1" min="0" max="${max}" value="${value ?? ""}" placeholder="—" ${required ? "required" : ""}></div>`;
  const picker = `<select id="curvePicker" aria-label="${t("curvePoint")}">${levels().map((p,i) =>
    `<option value="${i}" ${i===selected?"selected":""}>${pointText(p)}${levels().some((q,j)=> j!==i && q.up===p.up && q.duty===p.duty) ? ` (#${i+1})` : ""}</option>`).join("")}</select>`;
  return `${line(h("curvePoint"),picker)}
    <div class="curveFields">${field("curveUp",point.up,254,true)}${field("curveDuty",point.duty,100,true)}
    <details><summary>${t("additional")}</summary>${field("curveDown",point.down,254,false)}</details></div>
    <div class="curveActions">${btn("setLevel",t("updateLevel"),"secondary")}
    ${levels().length > 1 ? btn("removeLevel") : ""}</div>`;
}
function curveEditor() {
  const tabs = processors.map(id => `<button data-channel="${id}" aria-pressed="${channel === id}">${id.toUpperCase()}</button>`).join("");
  const canApply = fanWriteEnabled() && curveReady() && !pendingApply;
  const apply = `<button data-action="applyCurve" class="primary" ${canApply ? "" : "disabled"}>${t("apply")}</button>`;
  return `<div class="grid editor">${panel(
    line(h("curveTitle"),`<div class="segments">${tabs}${apply}</div>`) +
    line(`<strong>${t("curvePresets")}</strong>`, `<span class="accent" id="curveStatus"></span>`) +
    presetButtons() +
    line(`<strong>↑ ${t("curveAxis")}</strong>`,`<small>${t("drag")}</small>`,"axisTitle") + graph() +
    `<div class="curveActions">${btn("openCurve",t("openCurve"),"secondary")}${btn("reset")}${btn("saveCurve",t("saveCurve"),"primary")}</div>`)}
    <div class="stack">${levels().length ? panel(`<div id="levelEditor">${levelEditor()}</div>`) : ""}
    ${panel(h("fans")+live("fanRestore")+live("currentPwm")+live("fanRows")+live("fanBoost"))}</div></div>`;
}
function selectPoint(index) {
  selected = index;
  document.querySelectorAll("[data-point]").forEach(el => el.classList.toggle("chosen", +el.dataset.point === selected));
  $("#levelEditor").innerHTML = levelEditor();
  syncCurve();
}
function pointValue(b,v,temp) {
  if (selected !== +b.dataset.point) selectPoint(+b.dataset.point);
  const max = +b.parentElement.dataset.max;
  const p = levels()[selected];
  p.up = Math.max(0,Math.min(max,254,Math.round(temp ?? p.up)));
  b.style.left = p.up*100/max + "%";
  b.setAttribute("aria-label",`${p.up} °C`);
  $("#curveUp").value = p.up;
  const duty = Math.max(0,Math.min(100,Math.round(v)));
  levels()[selected].duty = duty;
  b.style.bottom = duty + "%";
  b.setAttribute("aria-valuenow",duty);
  $("#curveDuty").value = duty;
  $("#curvePicker").options[selected].textContent = pointText(p);
  const [path,fill] = curvePath(max);
  $(".graph polygon").setAttribute("points",fill);
  $(".graph polyline").setAttribute("points",path);
  syncCurve();
}
