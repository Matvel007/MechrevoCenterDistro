"use strict";
// Drafts are separate from device state, including when a factory file is opened.
const freshCurve = () => ({ version: 1, source: "", cpu: [], gpu: [] });
const cloneCurve = (value) => JSON.parse(JSON.stringify(value));
let savedCurve = app.curves || freshCurve();
let draft = cloneCurve(savedCurve);
let channel = draft.cpu.length || !draft.gpu.length ? "cpu" : "gpu";
let selected = 0, pendingCurve = null;
const levels = () => draft[channel];
const dirtyCurve = () => JSON.stringify(savedCurve) !== JSON.stringify(draft);

function importCurve(value) {
  if (!value) return notify("curveInvalid");
  if (dirtyCurve() || pendingCurve) return notify("curveUnsaved");
  draft = value;
  selected = 0;
  channel = draft.cpu.length ? "cpu" : "gpu";
  render();
}
function curveSaved(ok) {
  if (ok) {
    savedCurve = pendingCurve;
    app.curves = savedCurve;
  }
  pendingCurve = null;
  const key = ok ? "curveStored" : "saveError";
  log(t(key), ok ? "INFO" : "ERROR");
  notify(key);
  if (page === "curve") syncCurve();
}
function syncCurve() {
  const dirty = dirtyCurve() || !!$(".curveFields.edited");
  for (const action of ["saveCurve", "reset", "openCurve"]) {
    $(`[data-action="${action}"]`).disabled = !!pendingCurve || (action === "openCurve" ? dirty : !dirty);
  }
  $("#curveStatus").textContent = t(dirty ? "curveUnsaved" : app.curves === false ? "curveInvalid" : "localOnly");
}
function commitLevel() {
  const inputs = [...document.querySelectorAll(".curveFields input")];
  if (!inputs.every((el) => el.reportValidity())) return false;
  const [up, down, duty] = inputs.map(el => el.value === "" ? null : el.valueAsNumber);
  levels()[selected] = { up, down, duty };
  return true;
}
function curveAction(action) {
  switch (action) {
    case "openCurve": send("openCurve"); return;
    case "saveCurve":
      if ($(".curveFields.edited") && !commitLevel()) return;
      pendingCurve = cloneCurve(draft);
      render();
      send("saveCurve:" + JSON.stringify(pendingCurve));
      return;
    case "reset": draft = cloneCurve(savedCurve); selected = 0; break;
    case "addLevel": selected = levels().length; break;
    case "removeLevel":
      levels().splice(selected, 1);
      selected = Math.max(0, selected - 1);
      break;
    case "setLevel": if (!commitLevel()) return; break;
    default: return false;
  }
  render();
  if (action === "addLevel") $(".curveFields input").focus();
}
// X is a table level, not an interpolated temperature. Both thresholds are editable.
function xLevel(i) {
  return levels().length === 1 ? 50 : i * 100 / (levels().length - 1);
}
function curvePath() {
  return levels().map((p,i) => `${xLevel(i)},${100-p.duty}`).join(" ");
}
function graph() {
  const path = curvePath();
  const dots = levels().map((p,i) =>
    `<button role="slider" data-point="${i}" style="left:${xLevel(i)}%;bottom:${p.duty}%"
       aria-label="${t("curveLevel", i + 1)}" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${p.duty}"
       aria-orientation="vertical" class="${i === selected ? "chosen" : ""}"></button>
     <em style="left:${xLevel(i)}%">${i + 1}</em>`).join("");
  return `<div class="graph" style="--steps:${Math.max(1,levels().length-1)}" title="${t("drag")}">
    <svg viewBox="0 0 100 100" preserveAspectRatio="none">
    <defs><linearGradient id="shade" x2="0" y2="1"><stop stop-color="currentColor" stop-opacity=".28"/><stop offset="1" stop-color="currentColor" stop-opacity="0"/></linearGradient></defs>
    <polygon fill="url(#shade)" points="0,100 ${path} 100,100"/><polyline points="${path}" stroke="currentColor" fill="none" stroke-width="3" vector-effect="non-scaling-stroke"/></svg>
    ${[0,20,40,60,80,100].map(n => `<span style="bottom:${n}%">${n}%</span>`).join("")}
    ${dots || `<p class="curveEmpty">${t("curveEmpty")}</p>`}</div>`;
}
function levelEditor() {
  const point = levels()[selected];
  const field = (key, value, max, required) =>
    `<label>${t(key)}<input type="number" step="1" min="0" max="${max}" value="${value ?? ""}" placeholder="—" ${required ? "required" : ""}></label>`;
  return `<h2>${t("curveLevel",selected+1)}</h2>
    <div class="curveFields">${field("curveUp",point?.up,254,!point)}${field("curveDown",point?.down,254,false)}${field("curveDuty",point?.duty,100,true)}</div>
    <div class="curveActions">${btn("setLevel",t(point ? "updateLevel" : "addLevel"),"secondary")}
    ${point ? btn("removeLevel",t("removeLevel")) : ""}</div>`;
}
function curveEditor() {
  const tabs = processors.map(id => `<button data-channel="${id}" aria-pressed="${channel === id}">${id.toUpperCase()}</button>`).join("");
  return `<div class="grid editor">${panel(
    line(h("curveTitle"),`<div class="segments">${tabs}</div>`) +
    line(`<span class="curveName">${draft.source ? esc(draft.source) : t("curveDraft")}</span>`, `<span class="accent" id="curveStatus"></span>`) +
    graph() +
    `<div class="curveActions">${btn("openCurve",t("openCurve"),"secondary")}${btn("reset")}${btn("saveCurve",t("saveCurve"),"primary")}</div>` +
    `<p>${t("curveLocalHint")}</p>`)}
    <div class="stack">${panel(`<div id="levelEditor">${levelEditor()}</div>
    <button data-action="addLevel" class="accent" ${levels().length >= 16 || !levels()[selected] ? "hidden" : ""}>＋ ${t("addLevel")}</button>`)}
    ${panel(h("fans")+live("fanRows")+lockedToggle("boost","unsupported"))}</div></div>`;
}
function selectPoint(b) {
  selected = +b.dataset.point;
  document.querySelectorAll("[data-point]").forEach(el => el.classList.toggle("chosen", el === b));
  $("#levelEditor").innerHTML = levelEditor();
  $('[data-action="addLevel"]').hidden = levels().length >= 16;
  syncCurve();
}
function pointValue(b,v) {
  if (selected !== +b.dataset.point) selectPoint(b);
  const duty = Math.max(0,Math.min(100,Math.round(v)));
  levels()[selected].duty = duty;
  b.style.bottom = duty + "%";
  b.setAttribute("aria-valuenow",duty);
  $(".curveFields input[max='100']").value = duty;
  const path = curvePath();
  $(".graph polygon").setAttribute("points",`0,100 ${path} 100,100`);
  $(".graph polyline").setAttribute("points",path);
  syncCurve();
}
