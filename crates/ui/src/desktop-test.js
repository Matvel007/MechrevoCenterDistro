(() => {
  try {
  const errors = [];
  for (const [tag, expected] of [
    ["ru_RU.UTF-8", "ru"], ["en_US.UTF-8", "en"], ["de_DE.UTF-8", "de"],
    ["es_ES.UTF-8", "es"], ["fr_FR.UTF-8", "fr"], ["zh_CN.UTF-8", "zh-CN"],
    ["pt_BR.UTF-8", "en"], ["C", "en"],
  ]) {
    if (defaultLanguage(tag) !== expected) return `system language: ${tag}`;
  }
  const originalData = data;
  revealedSerial = null;
  serialBusy = false;
  turboBusy = false;
  go("home");
  const asleep = {...originalData, controller_gpu_temp:49, gpus:[
    {id:"a",name:"integrated",sleeping:false},{id:"b",name:"discrete",sleeping:true}]};
  measure(asleep);
  const gpuGauge = () => $("footer .gauge:nth-child(2)").textContent;
  if (!gpuGauge().includes("49°C") || !gpuGauge().includes("EC") || gpu()?.load != null)
    return "sleeping GPU sensor";
  measure({...asleep,controller_gpu_temp:null});
  if (gpuGauge().includes("49°C")) return "stale controller temperature";
  measure({...asleep,gpus:[{id:"b",name:"discrete",temp:57,load:10,sleeping:false}]});
  if (!gpuGauge().includes("57°C") || gpuGauge().includes("EC")) return "GPU driver priority";
  measure({ ...originalData, model: "Long model ".repeat(45) });
  if (!document.body.classList.contains("dark") || main.scrollWidth > main.clientWidth + 1)
    return "dark theme or model overflow";
  go("home");
  const tile = $(".tile");
  const fanPath = $(".tile .cool path")?.getAttribute("d");
  if (!$(".tile .power .flash") || !$(".tile .perf .scan") || !fanPath || !app.art.fan.includes(fanPath))
    return "home icons";
  tile.focus();
  tile.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
  if (document.activeElement !== tile.nextElementSibling) return "Apex navigation";
  tile.focus();
  measure({
    ...originalData,
    model: "<unknown>",
    cpu_temp: null,
    gpus: [],
    power: { batteries: [], online: null },
  });
  if (
    document.activeElement !== tile ||
    $(".identity h1").textContent !== "<unknown>" ||
    $(".stats strong").textContent !== "—"
  )
    return "missing sensors";
  go("power");
  if (!main.textContent.includes(t("noBattery"))) return "missing battery";
  measure(originalData);
  for (const lang of Object.keys(dict)) {
    prefs.lang = lang;
    for (const key of Object.keys(views)) {
      page = key;
      render();
      if (key === "home") {
        const tiles = [...document.querySelectorAll(".tile")];
        main.scrollTop = 100;
        window.scrollTo(0, 100);
        if (
          main.scrollTop ||
          window.scrollY ||
          tiles.length !== 6 ||
          tiles.some(
            (b) =>
              b.getBoundingClientRect().bottom > $("footer").getBoundingClientRect().top ||
              b.scrollHeight > b.clientHeight + 1 ||
              b.scrollWidth > b.clientWidth + 1,
          ) ||
          $(".identity").scrollHeight > $(".identity").clientHeight + 1
        )
          errors.push([lang, "home overflow", innerWidth, innerHeight, main.scrollHeight, main.clientHeight]);
      }
      if (main.scrollWidth > main.clientWidth + 1 || header.scrollWidth > innerWidth + 1)
        errors.push([lang, key, innerWidth, main.scrollWidth, header.scrollWidth]);
    }
  }
  go("home");
  for (const [status, percent, animated] of [
    ["Charging", 92, true], ["Charging", 100, false], ["Not charging", 92, false], ["Discharging", 55, false],
  ]) {
    measure({...originalData, power:{online:status !== "Discharging", batteries:[{status,percent}]}});
    if (!!$(".battery[data-charging]") !== animated || $(".battery i").style.width !== percent+"%")
      return "battery charging indicator";
  }
  measure(originalData);
  $('[data-action="light"]').click();
  const zones = () => $('[data-live="lightingZones"]').textContent;
  measure({...originalData, lighting:[{device:"vendor:rgb:logo",kind:"lightLogo",color:"lightRgb"}],
    features:[{device:"vendor:rgb:logo",operation:"lightLogo",access:"readOnly",percent:0}]});
  if (!zones().includes(t("lightLogo")) || !zones().includes("0%")) return "lighting inventory";
  measure({...originalData, keyboard:null, lighting:[]});
  if (!zones().includes(t("noLightingZones")) || zones().includes("vendor:rgb:logo")) return "stale lighting zone";
  measure({...originalData,keyboard:null});
  $('[data-key="color"]').click();
  if (state.color !== palette[0]) return "color";
  $('[data-toggle="keyboard"]').click();
  if (state.keyboard === sample.keyboard) return "keyboard";
  state.keyboard = sample.keyboard;
  measure(originalData);
  const templates = app.templates;
  const resetCurveState = () => {
    app.curves = null;
    curvePreset = "auto";
    savedCurve = freshCurve();
    draft = cloneCurve(savedCurve);
    loadedMode = null;
    pendingCurve = null;
    pendingApply = null;
  };
  go("auto");
  measure({...originalData, fan_controls:[{label:"pwm4",mode:"fanManual"}]});
  if (!$('[data-live="fanControl"]').textContent.includes(t("fanManual"))) return "manual fan state";
  measure({...originalData, fan_controls:[], fanStatus:null});
  if (!$('[data-live="fanControl"]').textContent.includes(t("fanControlUnknown"))) return "stale fan state";
  measure({...originalData, fan_controls:[], fanStatus:"mode=balanced universal=true split=true enabled=true write=enabled reason=verifiedTransport"});
  if (!$('[data-live="fanControl"]').textContent.includes(t("fanCustomActive")) || !$('[data-action="restoreCurve"]')) return "custom fan state";
  go("home");
  $('[data-action="cool"]').click();
  if (page !== "curve" || !$('nav .active[data-action="curve"]')) return "custom cooling tab";
  go("auto");
  measure({...originalData, fan_controls:[], fanStatus:"mode=balanced universal=true split=false enabled=false write=enabled reason=verifiedTransport"});
  if (!$('[data-live="fanControl"]').textContent.includes(t("fanAutoActive"))) return "auto fan state";
  measure({...originalData, fan_controls:[], fanStatus:"mode=balanced universal=true split=true enabled=true write=enabled reason=verifiedTransport"});
  go("curve");
  if (!document.querySelector('[data-live="fanRestore"] [data-action="restoreCurve"]') ||
      document.querySelector('.editor .line [data-action="restoreCurve"]')) return "curve restore";
  measure({...originalData, fan_controls:[], fanStatus:"mode=balanced universal=true split=false enabled=false write=enabled reason=verifiedTransport"});
  if (document.querySelector('[data-live="fanRestore"] [data-action="restoreCurve"]')) return "stale curve restore";
  go("auto");
  go("home");
  $('[data-action="cool"]').click();
  if (page !== "auto" || !$(".rotor svg") || !$('nav .active[data-action="auto"]')) return "automatic cooling tab";
  if (prefs.motion && app.motion && !matchMedia("(prefers-reduced-motion: reduce)").matches &&
      !document.hidden && (getComputedStyle($(".rotor .fan-blades")).animationName !== "spin" ||
      getComputedStyle($(".rotor svg")).animationName !== "none")) return "automatic rotor";
  measure({...originalData, oemMode:"balanced", pwm:{2:0}});
  measure({...originalData, oemMode:"balanced", pwm:{2:28}});
  if (!$('[data-live="pwmRows"] polyline')) return "PWM history";
  const tach = { ...originalData, pwm:{1:25,2:0}, fans:[
    {label:"second",inou_channel:2,rpm:0},{label:"first",inou_channel:1,rpm:5109}] };
  measure(tach);
  const tachRows = [...document.querySelectorAll('[data-live="pwmRows"] .tach')];
  if (!tachRows[0]?.textContent.includes(t("rpm",fmt(5109,0))) ||
      !tachRows[1]?.textContent.includes(t("rpm",0)) || $('[data-live="fanRows"]').textContent) return "tach association";
  measure({...tach,fans:[{label:"first",inou_channel:1,rpm:null}]});
  if ($('[data-live="pwmRows"] .tach strong').textContent !== t("none")) return "stale RPM";
  historyPoints = [];
  measure({...originalData, oemMode:"performance", pwm:{2:45}});
  if ($('[data-live="pwmRows"] polyline')) return "mixed PWM modes";
  app.templates = {
    balanced: {version:1,source:"Gaming",cpu:[{up:55,down:48,duty:61}],gpu:[]},
    performance: {version:1,source:"Turbo",cpu:[{up:66,down:49,duty:73}],gpu:[{up:60,down:45,duty:68}]},
  };
  resetCurveState();
  measure({...originalData, oemMode:null, profile:"balanced"});
  go("curve");
  if ($("[data-point]")) return "Linux profile selected OEM curve";
  measure({...originalData, oemMode:"balanced"});
  if (levels()[0]?.duty !== 61) return "standard curve";
  $('[data-preset="performance"]').click();
  if (presetMode() !== "performance") return "Turbo not mapped to OEM";
  {
    const handler = window.webkit.messageHandlers.ui, post = handler.postMessage;
    let request;
    handler.postMessage = m => { if (!m.startsWith("log:")) request = m; };
    try {
      measure({...originalData, oemMode:"balanced", oemModes:["balanced","performance"]});
      $('[data-action="applyCurve"]').click();
      if (request !== "oem:performance") return "Turbo sent as manual table";
      oemModeDone("oemModeChanged");
      measure({...originalData, oemMode:"balanced"});
      if (levels()[0]?.duty !== 61) return "preset failed to follow hardware";
      $('[data-preset="performance"]').click();
    } finally { handler.postMessage = post; }
  }
  $('[data-channel="gpu"]').click();
  if (levels()[0]?.duty !== 68 || data.oemMode !== "balanced") return "paired GPU preset";
  $('[data-channel="cpu"]').click();
  if (levels()[0]?.duty !== 73) return "paired CPU preset";
  $('[data-preset="auto"]').click();
  if (levels()[0]?.duty !== 61) return "follow mode";
  measure({...originalData, oemMode:"performance"});
  if (levels()[0]?.duty !== 73) return "standard mode change";
  pointValue($("[data-point]"), 71);
  if (presetMode() !== null) return "edited curve still OEM";
  if (!$('[data-preset="balanced"]').disabled) return "unprotected draft";
  measure({...originalData, oemMode:"balanced"});
  if (levels()[0]?.duty !== 71 || app.templates.performance.cpu[0].duty !== 73) return "lost curve edits";
  $('[data-action="reset"]').click();
  if (levels()[0]?.duty !== 61) return "current template reset";
  app.templates = templates;
  measure({...originalData, oemMode:null});
  if ($("[data-point]") || !$('[data-action="saveCurve"]').disabled) return "invented curve";
  if ($("#levelEditor")) return "empty channel editor";
  importCurve({version:1,source:"test",cpu:[{up:45,down:40,duty:30},{up:65,down:57,duty:51}],gpu:[]});
  const point = $('[data-point="1"]');
  if (point.style.left !== "65%") return "temperature axis";
  point.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }));
  if (draft.cpu[1].up !== 64 || point.style.left !== "64%" || draft.cpu[1].duty !== 51) return "temperature edit";
  point.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true }));
  if (draft.cpu[1].duty !== 52 || draft.cpu[1].down !== 57) return "curve";
  const guides = $(".curveGuides").getBoundingClientRect();
  const dot = point.getBoundingClientRect();
  if (Math.abs(guides.right - dot.x - dot.width/2) > 1 ||
      Math.abs(guides.top - dot.y - dot.height/2) > 1) return "curve guides";
  if ($(".curveAxes").getBoundingClientRect().bottom >=
      $(".curveActions").getBoundingClientRect().top) return "curve axis overlap";
  $('[data-channel="gpu"]').click();
  if ($("[data-point]")) return "GPU curve contamination";
  $('[data-channel="cpu"]').click();
  if ($('[data-point="1"]').getAttribute("aria-valuenow") !== "52") return "channel switch";
  const curveThreshold = $(".curveFields input");
  curveThreshold.value = 49;
  curveThreshold.dispatchEvent(new Event("input", { bubbles: true }));
  $('[data-action="setLevel"]').click();
  if (draft.cpu[0].up !== 49) return "curve threshold";
  $('[data-action="reset"]').click();
  if ($("[data-point]") || dirtyCurve()) return "curve reset";
  measure(originalData);
  go("console");
  if (!$("#log").textContent.includes("DEMO")) return "logging";
  log("filterable info", "INFO", "monitor");
  log("filterable warning", "WARN", "power");
  log("filterable error", "ERROR", "monitor");
  if (!/^\S+\s{2}INFO\s{2}monitor\s{2}ui-\d+\s{2}filterable info$/.test(events.at(-3)))
    return "log formatting";
  if (!$("#logLevel") || !$("#logComponent") || !$("#logSearch")) return "log filters";
  $("#logLevel").value = "ERROR";
  $("#logLevel").dispatchEvent(new Event("change", { bubbles: true }));
  if (!$("#log").textContent.includes("ERROR") || $("#log").textContent.includes("filterable info"))
    return "level filter";
  $("#logLevel").value = "all";
  $("#logLevel").dispatchEvent(new Event("change", { bubbles: true }));
  $("#logComponent").value = "power";
  $("#logComponent").dispatchEvent(new Event("input", { bubbles: true }));
  if (!$("#log").textContent.includes("filterable warning") || $("#log").textContent.includes("filterable error"))
    return "component filter";
  $("#logComponent").value = "";
  $("#logSearch").value = "ui-";
  $("#logSearch").dispatchEvent(new Event("input", { bubbles: true }));
  if (!$("#log").textContent.includes("ui-")) return "request filter";
  $("#logSearch").value = "";
  $("#logSearch").dispatchEvent(new Event("input", { bubbles: true }));
  const bridge = window.webkit.messageHandlers.ui;
  const original = bridge.postMessage;
  let copied;
  let rateRequests = 0;
  bridge.postMessage = (message) => {
    if (message === "rates") rateRequests++;
    if (!message.startsWith("drag:") && !message.startsWith("log:")) copied = message;
  };
  go("general");
  $('[data-tab="general:quick"]').click();
  const padButton = () => $('[data-action="touchpad"]');
  const pad = {token:"test",enabled:true,writable:true};
  measure({...originalData,pad});
  padButton().click();
  if (copied !== 'touchpad:["test",true]' || !padButton().disabled || padButton().getAttribute("aria-checked") !== "true") return "pad pending";
  padDone("padFailed");
  measure({...originalData,pad:{...pad,writable:false,enabled:false}});
  if (!padButton().disabled || padButton().getAttribute("aria-checked") !== "false") return "pad read-only";
  measure({...originalData,pad:{reason:"padKdeOnly"}});
  if (padButton() || !main.textContent.includes(t("padKdeOnly"))) return "pad KDE-only reason";
  measure({...originalData,pad:{reason:"padUnavailable"}});
  if (padButton() || !main.textContent.includes(t("padUnavailable"))) return "pad unavailable reason";
  measure({...originalData,pad:null});
  if (padButton()) return "pad removed";
  const mic = {index:42,label:"USB <test>",muted:false};
  measure({...originalData,mic});
  const mute = $('[data-action="mic"]');
  mute.click();
  if (copied !== "mic:"+JSON.stringify(mic) || !mute.disabled || mute.getAttribute("aria-checked")!=="false") return "mic pending";
  quickDone("micFailed");
  measure({...originalData,mic:null});
  if ($('[data-action="mic"]')) return "stale mic";
  const camera = {token:"uvc", enabled:true, writable:true};
  measure({...originalData,camera});
  const video = $('[data-action="camera"]');
  video.click();
  if (copied !== 'camera:["uvc",true]' || !video.disabled || video.getAttribute("aria-checked") !== "true") return "camera pending";
  quickDone("denied");
  measure({...originalData,camera:{...camera,enabled:false}});
  if ($('[data-action="camera"]') !== video || video.getAttribute("aria-checked") !== "false")
    return "switch node replaced";
  measure({...originalData,camera:{...camera,writable:false}});
  if ($('[data-action="camera"]')) return "camera missing helper";
  measure({...originalData,win:{locked:false,writable:true}});
  const winButton = $('[data-action="win"]');
  winButton.click();
  if (copied !== "win:false" || !winButton.disabled || winButton.getAttribute("aria-checked") !== "false") return "Win lock pending";
  winBusy = false;
  measure({...originalData,win:{locked:true,writable:false}});
  if (!$('[data-action="win"]').disabled || $('[data-action="win"]').getAttribute("aria-checked") !== "true") return "Win lock readback";
  measure({...originalData,win:null});
  if ($('[data-action="win"]')) return "Win lock unavailable";
  measure({...originalData,fnLock:{locked:false,writable:true}});
  const fn = $('[data-action="fnLock"]');
  fn.click();
  if (copied !== "fnLock:false" || !fn.disabled || fn.getAttribute("aria-checked") !== "false") return "Fn pending";
  quickDone("fnFailed");
  measure({...originalData,fnLock:null});
  if (!$('[data-toggle="fnKeyLock"]')?.disabled) return "Fn unsupported";
  go("additional");
  for (const setup of [false,true]) {
    measure({...originalData,setup});
    const flag = $('[data-action="setup"]');
    flag.click();
    if (copied !== "setup:"+setup || flag.getAttribute("aria-checked")!==String(setup)) return "UEFI request";
    quickDone("setupFailed");
  }
  for (const cpuMenu of [false,true]) {
    measure({...originalData, cpuMenu, mux:{writable:true}});
    const menu = $('[data-action="cpuMenu"]');
    menu.click();
    if (copied !== "cpuMenu:"+cpuMenu || !menu.disabled || menu.getAttribute("aria-checked") !== String(cpuMenu)) return "CPU menu pending";
    quickDone("menuFailed");
  }
  measure({...originalData,setup:null,cpuMenu:null});
  if ($('[data-action="setup"]') || !$('[data-toggle="cpuMenu"]').disabled) return "unsupported setup";
  generalTab = "display";
  go("light");
  const kbd = (token, writable = true) => measure({...originalData,keyboard:{token,writable}});
  kbd("0000000301");
  if (state.color !== "#000000" || state.effect !== "spectrum") return "black keyboard readback";
  const blackLevel = $('[data-key="intensity"]');
  blackLevel.value = 100;
  blackLevel.dispatchEvent(new Event("change",{bubbles:true}));
  if (state.color === "#000000" || keyboardDraft().slice(0,6) === "000000") return "black keyboard draft";
  kbd("0032320000");
  const ledApply = () => $('[data-action="applyKeyboard"]');
  if (state.keyboard || !ledApply().disabled || state.color !== "#00ffff") return "EC keyboard readback";
  const level = $('[data-key="intensity"]');
  level.value = 50;
  level.dispatchEvent(new Event("change",{bubbles:true}));
  ledApply().click();
  if (copied !== "keyboard:00323200000032320200" || !ledApply().disabled) return "keyboard request";
  keyboardDone("keyboardFailed");
  if (state.keyboard) return "optimistic keyboard";
  kbd("3200000301");
  if (state.effect!=="spectrum" || state.intensity!==75 || state.color!=="#ff0000") return "Fn refresh";
  $('[data-key="color"]').click();
  if (state.effect !== "spectrum") return "color reset effect";
  const spectrumDraft = keyboardDraft();
  ledApply().click();
  if (copied !== "keyboard:3200000301" + spectrumDraft || !ledApply().disabled) return "spectrum request";
  keyboardDone("keyboardApplied");
  if (state.effect !== "spectrum" || !ledApply().disabled) return "spectrum snapback";
  kbd("3200000301",false);
  $('[data-toggle="keyboard"]').click();
  if (!ledApply().disabled) return "keyboard read-only";
  measure(originalData);
  go("auto");
  const boost = () => $('[data-action="fanBoost"]');
  const openedBoost = boost();
  measure(originalData);
  if (boost() !== openedBoost) return "boost rebuilt after open";
  measure({...originalData, fanStatus:"write=enabled boost=off"});
  boost().click();
  if (copied !== "boost:on" || !boost().disabled || boost().getAttribute("aria-checked") !== "false") return "optimistic boost";
  const pendingBoost = boost();
  measure({...originalData, fanStatus:"write=enabled boost=off"});
  if (boost() !== pendingBoost) return "boost switch rebuilt";
  boostDone(true);
  measure({...originalData, fanStatus:"write=enabled boost=on"});
  if (boost().getAttribute("aria-checked") !== "true") return "boost readback";
  boost().click();
  if (copied !== "boost:off") return "boost off";
  boostDone(false);
  measure({...originalData, fanStatus:null});
  if (boost() || !$('[data-toggle="boost"]')?.disabled) return "boost disappeared";
  measure(originalData);
  go("console");
  const copyExpected = "copy:" + allEvents().join("\n") + "\n\n" + t("report") + "\n" + reportText();
  $('[data-action="copy"]').click();
  if (copied !== copyExpected || !copied.includes("filterable info") ||
      !copyExpected.includes(t("report")) || !copyExpected.includes(t("model")))
    return "copy";
  go("report");
  const preview = $("#log").textContent;
  measure({ ...originalData, model: "after preview" });
  $('[data-action="saveReport"]').click();
  if (copied !== "export:" + preview || preview.includes("after preview")) return "export mismatch";
  measure(originalData);
  go("settings");
  const switchAnimations = [...document.styleSheets].flatMap(sheet => [...sheet.cssRules])
    .filter(rule => rule.selectorText?.includes('[role="switch"]') &&
      rule.style.animationName && rule.style.animationName !== "none");
  if (switchAnimations.length) return "switch restart animation";
  const stableToggle = $('[data-toggle="motion"]');
  stableToggle.click();
  if ($('[data-toggle="motion"]') !== stableToggle ||
      stableToggle.getAttribute("aria-checked") !== String(prefs.motion))
    return "toggle redraw";
  stableToggle.click();
  if (!main.textContent.includes(app.version)) return "version";
  go("power");
  $('[data-tab="battery:linuxTab"]').click();
  go("home");
  go("power");
  if (!$('[data-tab="battery:overview"].active')) return "power tab reset";
  go("general");
  $('[data-tab="general:quick"]').click();
  go("home");
  go("general");
  if (!$('[data-tab="general:display"].active')) return "general tab reset";
  go("settings");
  $('[data-action="github"]').click();
  if (copied !== "github") return "github";
  go("general");
  if (!$('[data-tab="general:display"]')) return "general display";
  rateRequests = 0;
  $('[data-tab="general:display"]').click();
  if (!document.hidden && rateRequests !== 1) return "nested display never requested rates";
  const muxSample = (active, requested, failed = false) =>
    measure({...originalData, mux:{active,requested,writable:true,failed}});
  muxSample(4,4);
  $('[data-mux="dgpu"]').click();
  if (!$("#muxDialog")?.open || copied === "mux:dgpu") return "unconfirmed GPU change";
  $("#muxDialog .primary").click();
  if (copied !== "mux:dgpu" || !$('[data-mux="dgpu"]').disabled) return "GPU request";
  $("#muxDialog")?.remove();
  muxDone("muxSaved");
  muxSample(4,2);
  if (!$('[data-mux="cancel"]') || $('[data-mux="hybrid"]').getAttribute("aria-pressed") !== "true") return "optimistic GPU";
  $('[data-mux="restart"]').click();
  $("#muxDialog .secondary").click();
  if (copied === "mux:restart") return "unconfirmed reboot";
  $("#muxDialog")?.remove();
  $('[data-mux="cancel"]').click();
  $("#muxDialog .primary").click();
  if (copied !== "mux:cancel") return "GPU cancellation";
  $("#muxDialog")?.remove();
  muxDone("denied");
  muxSample(4,2,true);
  if (!main.textContent.includes(t("muxMismatch"))) return "GPU boot mismatch";
  muxSample(2,2);
  if ($('[data-mux="cancel"]') || $('[data-mux="hybrid"]').disabled) return "GPU return";
  measure({...originalData,mux:null});
  if (!$('[data-mux="dgpu"]').disabled) return "unsupported GPU";
  measure(originalData);
  $('[data-tab="general:additional"]').click();
  if (!main.textContent.includes(t("advancedBios")) || !$('[data-live="cpuMenu"]') ||
      main.scrollWidth > main.clientWidth + 1) return "BIOS lock";
  $('[data-tab="general:quick"]').click();
  if (!main.textContent.includes(t("quickSwitch")) || !$('[data-live="fnLock"]')) return "quick switch";
  go("mode");
  changingProfile = false;
  measure({...originalData, oemMode:"balanced", oemModes:["balanced","power-saver","performance"],
    fanStatus:"split=true enabled=true write=enabled custom=true"});
  if (!$('.card[data-action="curve"][aria-pressed="true"]') || $('[data-oem][aria-pressed="true"]')) return "custom mode selection";
  $('[data-oem="balanced"]').click();
  if (copied !== "oem:balanced") return "cannot exit custom into base mode";
  oemModeDone("oemModeChanged");
  const automatic = {...originalData, fanStatus:"split=false enabled=false write=enabled"};
  measure({ ...originalData, oemMode: null, oemModes: [], oemError: "oemUnverified" });
  if ($("[data-oem]") || !main.textContent.includes(t("oemUnverified"))) return "unknown controller";
  measure({ ...originalData, oemMode: "balanced", oemModes: [] });
  if (!$('[data-oem="balanced"]')?.disabled || !main.textContent.includes(t("oemReadOnly"))) return "read-only OEM";
  measure({ ...automatic, oemMode: "balanced", oemModes: ["balanced", "power-saver"] });
  if (document.querySelectorAll("[data-oem]").length !== 2) return "available OEM modes";
  copied = undefined;
  $('[data-oem="power-saver"]').click();
  if (
    copied !== "oem:power-saver" ||
    $('[data-oem="balanced"]').getAttribute("aria-pressed") !== "true"
  ) return "optimistic OEM mode";
  oemModeDone("oemModeChanged");
  measure({ ...automatic, oemMode: "power-saver", oemModes: ["balanced", "power-saver"] });
  if ($('[data-oem="power-saver"]').getAttribute("aria-pressed") !== "true") return "OEM refresh";
  prefs.autoProfiles = true;
  prefs.acProfile = "balanced";
  prefs.batteryProfile = "power-saver";
  const independent = { ...automatic, profile: "balanced", profiles: ["balanced", "power-saver"],
    oemMode: "performance", oemModes: ["performance"] };
  measure({ ...independent, power: { ...originalData.power, online: true } });
  copied = undefined;
  measure({ ...independent, power: { ...originalData.power, online: false } });
  if (copied !== "profile:power-saver" || !changingProfile ||
      $('[data-oem="performance"]')?.getAttribute("aria-pressed") !== "true") return "independent Linux profile";
  const powerSample = (online, profile) => measure({...independent, profile, power:{...originalData.power, online}});
  powerSample(true, "balanced");
  profileDone("profileChanged");
  if (!$("output").textContent.includes(t("autoBattery", t("eco")))) return "automatic reason";
  powerSample(true, "power-saver");
  if (copied !== "profile:balanced") return "missed reconnect";
  profileDone("profileChanged");
  powerSample(true, "balanced");
  copied = undefined;
  measure(null);
  measure({...independent, power:{...originalData.power, online:true},
    keyboard:{token:"0000000401"}, fans:[{rpm:1234},{rpm:2345}]}, true);
  const wakeLog = events.findLast(line => line.includes(t("resumed")));
  if (historyPoints.length !== 1 || changingProfile || copied ||
      !wakeLog?.includes(rpmText({rpm:2345})) || !wakeLog.includes(t("spectrum")))
    return "stale sample after resume";
  go("power");
  $('[data-tab="battery:linuxTab"]').click();
  if ($('[data-key="acProfile"]').value !== "balanced" ||
      $('[data-key="batteryProfile"]').value !== "power-saver") return "profile selectors";
  $('[data-profile="power-saver"]').click();
  profileDone("profileFailed");
  if (!prefs.autoProfiles) return "failed manual change disabled automation";
  $('[data-profile="power-saver"]').click();
  if (copied !== "profile:power-saver") return "manual request";
  profileDone("profileChanged");
  copied = undefined;
  measure(null);
  powerSample(false, "power-saver");
  powerSample(true, "power-saver");
  if (prefs.autoProfiles || changingProfile || copied) return "manual override lost";
  measure({...independent,features:[]});
  if (document.querySelectorAll('[data-tab^="battery:"]').length !== 2 ||
      !$('[data-tab="battery:linuxTab"].active')) return "unsupported power tabs";
  $('[data-tab="battery:overview"]').click();
  go("mode");
  $('[data-action="gpu"]').click();
  measure({...asleep,gpus:[{...asleep.gpus[0],drives_panel:true}]});
  if ($('[data-live="panelGpu"] strong').textContent !== "integrated" ||
      document.querySelectorAll('[data-live="gpuView"] h2').length !== 1) return "single GPU";
  measure({...asleep,gpus:[asleep.gpus[0],{...asleep.gpus[1],sleeping:false,drives_panel:true}]});
  if ($('[data-live="panelGpu"] strong').textContent !== "discrete" ||
      document.querySelectorAll('[data-live="gpuView"] h2').length !== 2) return "dual GPU";
  go("display");
  measure({...asleep, gpus:[{...asleep.gpus[0], drives_panel:true}, asleep.gpus[1]]});
  if ($('[data-live="panelGpu"] strong').textContent !== "integrated") return "panel GPU";
  measure(asleep);
  if ($('[data-live="panelGpu"] strong').textContent !== t("none")) return "stale panel GPU";
  showRates(null);
  if ($("#rates button") || !$("#rates").textContent.includes(t("noRates"))) return "no rate provider";
  showRates({unavailable: "kdeOnly"});
  if ($("#rates button") || !$("#rates").textContent.includes(t("noRatesKde"))) return "KDE-only rate provider";
  showRates({unavailable: "layout"});
  if ($("#rates button") || !$("#rates").textContent.includes(t("noRatesLayout"))) return "rate layout reason";
  showRates({
    token: "screen",
    active: 7,
    modes: [
      [7, 75],
      [9, 120],
    ],
  });
  $('[data-rate="9"]').click();
  if (copied !== "rate:screen:9" || !$("#rateDialog").open) return "mode request";
  confirmRate(15);
  $('[data-decision="cancel"]').click();
  if (copied !== "rateCancel") return "mode cancellation";
  rateDone("rateRestored");
  if ($("#rateDialog")) return "mode dialog";
  const slider = $("#panelLevel");
  const samplePanel = { ...originalData, panel: { token: "panel:200:100", percent: 50 } };
  measure(samplePanel);
  slider.value = 70;
  slider.dispatchEvent(new Event("input", { bubbles: true }));
  measure(samplePanel);
  if (slider.value !== "70" || copied.startsWith("brightness:")) return "brightness drag";
  slider.dispatchEvent(new Event("change", { bubbles: true }));
  if (copied !== "brightness:panel:200:100:70" || !slider.disabled) return "brightness request";
  brightnessDone("brightnessFailed");
  if (slider.disabled || slider.value !== "50") return "brightness readback";
  measure({ ...originalData, panel: null });
  if (!slider.disabled || !main.textContent.includes(t("noPanel"))) return "panel removed";
  go("power");
  const pack = {
    id: "test-pack",
    start: 35,
    end: 80,
    charge_mode: "Standard",
    charge_modes: ["Standard", "Long_Life"],
  };
  const samplePower = {
    ...originalData,
    power: { online: true, batteries: [pack] },
    features: ["charging", "end"].map((operation) => ({
      device: pack.id, operation, access: operation==="end"?"authorize":"writable"
    })),
   };
  measure(samplePower);
  if (!$('[data-live="powerView"] .flash') || main.textContent.includes("undefined")) return "battery icon";
  $('[data-tab="battery:charging"]').click();
  if ($('[data-charge="start"]')) return "unavailable start";
  $('[data-charge="end"]').click();
  if ($("#chargeDialog .primary").textContent !== t("authorizeApply")) return "charge authorization";
  const threshold = $("#chargeDialog input");
  threshold.value = 30;
  threshold.dispatchEvent(new Event("input"));
  if (!$("#chargeDialog .primary").disabled) return "crossed thresholds";
  threshold.value = 85;
  threshold.dispatchEvent(new Event("input"));
  measure({ ...samplePower, power: { ...samplePower.power, online: false } });
  $("#chargeDialog .primary").click();
  if (copied !== 'charging:["test-pack","end","80","85"]') return "charge request";
  chargeDone("chargeMismatch");
  if (!$('[data-charge="end"]').textContent.includes("80")) return "optimistic limit";
  measure({...samplePower,features:[]});
  if ($('[data-charge]') || !$('[data-tab="battery:overview"].active')) return "removed battery controls";
  measure(originalData);
  bridge.postMessage = original;
  go("console");
  $('[data-action="clear"]').click();
  if (logHistory.length || events.length || !$('[data-action="copy"]').disabled) return "clear";
  go("settings");
  const motion = prefs.motion;
  $('[data-toggle="motion"]').click();
  bridge.postMessage = (message) => {
    if (!message.startsWith("drag:") && !message.startsWith("log:")) copied = message;
  };
  $('[data-toggle="startup"]').click();
  if (copied !== "desktop:startup:on" || prefs.startup !== false) return "autostart request";
  desktopDone({ startup: true, tray: false, alerts: false });
  if (!prefs.startup || $('[data-toggle="startup"]').getAttribute("aria-checked") !== "true") return "autostart state";
  $('[data-toggle="startup"]').click();
  if (copied !== "desktop:startup:off") return "autostart disable";
  desktopDone({ startup: false, tray: false, alerts: false });
  if (prefs.startup) return "autostart reset";
  $('[data-toggle="startInTray"]').click();
  if (copied !== "desktop:startInTray:on" || prefs.startInTray !== false) return "start-in-tray request";
  desktopDone({ startup: false, tray: true, startInTray: true, alerts: false });
  if (!prefs.startInTray || !prefs.tray || $('[data-toggle="startInTray"]').getAttribute("aria-checked") !== "true")
    return "start-in-tray state";
  $('[data-toggle="startInTray"]').click();
  if (copied !== "desktop:startInTray:off") return "start-in-tray disable";
  desktopDone({ startup: false, tray: true, startInTray: false, alerts: false });
  if (prefs.startInTray) return "start-in-tray reset";
  bridge.postMessage = original;
  if (prefs.motion === motion || $('[data-toggle="motion"]').getAttribute("aria-checked") !== String(!motion))
    return "motion";
  $('[data-toggle="motion"]').click();
  turboBusy = false;
  go("cpu");
  measure({...originalData, turbo:{enabled:true,access:"authorize"}});
  const turboSwitch = $('[data-action="turbo"]');
  if (!turboSwitch || turboSwitch.disabled || turboSwitch.getAttribute("aria-checked") !== "false")
    return "turbo state";
  bridge.postMessage = (message) => { if (!message.startsWith("drag:") && !message.startsWith("log:")) copied = message; };
  turboSwitch.click();
  if (copied !== "turbo:[true,false]" || !turboSwitch.disabled) return "turbo request";
  turboDone("turboFailed");
  measure({...originalData, turbo:{enabled:false,access:"authorize"}});
  if ($('[data-action="turbo"]') !== turboSwitch || turboSwitch.getAttribute("aria-checked") !== "true" ||
      !$('[data-live="turbo"]').textContent.includes(t("turboDisabled"))) return "turbo readback";
  measure({...originalData, turbo:null});
  if (!$('[data-action="turbo"]').disabled ||
      !$('[data-live="turbo"]').textContent.includes(t("turboUnavailable"))) return "turbo unavailable";
  bridge.postMessage = original;
  measure(originalData);
  revealedSerial = null;
  serialBusy = false;
  const serialLogStart = events.length;
  go("system");
  const serialButton = $('[data-action="readSerial"]');
  if (!serialButton || !serialButton.textContent.includes(t("serialShow"))) return "serial action";
  bridge.postMessage = (message) => { if (!message.startsWith("drag:") && !message.startsWith("log:")) copied = message; };
  serialButton.click();
  if (copied !== "serial:read" || !serialButton.disabled) return "serial request";
  serialDone({ ok: false, reason: "denied" });
  if ($('[data-action="readSerial"]').disabled || !$('[data-live="hardware"]').textContent.includes(t("serialShow"))) return "serial failure state";
  if (!events.slice(serialLogStart).some(line => line.includes(t("denied")))) return "serial failure log";
  $('[data-action="readSerial"]').click();
  serialDone({ ok: true, serial: "TEST-SERIAL-123" });
  if (!$('[data-live="hardware"]').textContent.includes("TEST-SERIAL-123")) return "serial value missing";
  if (!events.slice(serialLogStart).some(line => line.includes(t("serialLoaded"))) ||
      events.slice(serialLogStart).some(line => line.includes("TEST-SERIAL-123"))) return "serial log leak";
  if (reportText().includes("TEST-SERIAL-123") || !reportText().includes(t("serialHidden"))) return "serial report leak";
  revealedSerial = null;
  serialBusy = false;
  bridge.postMessage = original;
  go("curve");
  const customPoints = Array.from({ length: 16 }, (_, i) => ({
    up: Math.min(100, i * 5), down: Math.max(0, i * 5 - 5), duty: Math.min(100, 20 + i * 5),
  }));
  importCurve({ version: 1, source: "test", cpu: customPoints, gpu: customPoints });
  if (!curveReady()) return "custom apply curve";
  bridge.postMessage = (message) => {
    if (!message.startsWith("drag:") && !message.startsWith("log:")) copied = message;
  };
  $('[data-action="applyCurve"]').click();
  if (!copied?.startsWith("applyCurve:") || !$('[data-preset="balanced"]').disabled)
    return "custom apply request";
  curveApplied("curveApplied");
  if (dirtyCurve() || curvePreset !== "local" || $('[data-preset="balanced"]').disabled)
    return "custom apply state";
  $('[data-preset="balanced"]').click();
  if (curvePreset !== "balanced" || dirtyCurve()) return "preset after custom apply";
  resetCurveState();
  bridge.postMessage = original;
  go("search");
  const input = $(".query input");
  input.value = t("brightness");
  input.dispatchEvent(new Event("input", { bubbles: true }));
  $(".result").click();
  if (page !== "display") return "search";
    return errors.length ? JSON.stringify(errors) : "ok";
  } catch (e) {
    return `TESTERR:${e?.toString?.() ?? e?.message ?? e}\n${e?.stack ?? ""}`;
  }
})();
