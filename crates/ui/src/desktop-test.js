(() => {
  try {
  const errors = [];
  const originalData = data;
  for (const theme of ["bright", "follow", "dark"]) {
    prefs.theme = theme;
    go("home");
    measure({ ...originalData, model: "Long model ".repeat(45) });
    if (!document.body.classList.contains(theme) || main.scrollWidth > main.clientWidth + 1)
      return "theme or model overflow";
  }
  go("home");
  const tile = $(".tile");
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
  $('[data-action="system"]').click();
  $('nav [data-action="caps"]').click();
  if (page !== "caps" || !main.textContent.includes(t("constraints"))) return "capabilities";
  $(".back").click();
  $('[data-action="light"]').click();
  $('[data-key="color"]').click();
  if (state.color !== palette[0]) return "color";
  $('[data-toggle="keyboard"]').click();
  if (state.keyboard === sample.keyboard) return "keyboard";
  state.keyboard = sample.keyboard;
  go("curve");
  const point = $('[data-point="1"]');
  const before = curves.cpu[1];
  point.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true }));
  if (curves.cpu[1] !== before + 1) return "curve";
  $('[data-action="reset"]').click();
  go("console");
  if (!$("#log").textContent.includes("DEMO")) return "logging";
  const bridge = window.webkit.messageHandlers.ui;
  const original = bridge.postMessage;
  let copied;
  bridge.postMessage = (message) => {
    copied = message;
  };
  $('[data-action="copy"]').click();
  if (copied !== "copy:" + $("#log").textContent) return "copy";
  go("report");
  const preview = $("#log").textContent;
  measure({ ...originalData, model: "after preview" });
  $('[data-action="saveReport"]').click();
  if (copied !== "export:" + preview || preview.includes("after preview")) return "export mismatch";
  measure(originalData);
  go("settings");
  if (!main.textContent.includes(app.version)) return "version";
  $('[data-action="github"]').click();
  if (copied !== "github") return "github";
  go("general");
  if (!$('[data-tab="general:display"]')) return "general display";
  $('[data-tab="general:quick"]').click();
  if (!main.textContent.includes(t("quickSwitch")) || !$('[data-toggle="winKeyLock"]').disabled) return "quick switch";
  go("spc");
  if (!main.textContent.includes(t("spcSettings")) || !$('[data-toggle="spcCpu"]').disabled) return "spc";
  go("mode");
  measure({ ...originalData, profile: "balanced", profiles: ["balanced", "power-saver"] });
  if (document.querySelectorAll("[data-profile]").length !== 2) return "available profiles";
  $('[data-profile="power-saver"]').click();
  if (
    copied !== "profile:power-saver" ||
    $('[data-profile="balanced"]').getAttribute("aria-pressed") !== "true"
  )
    return "optimistic profile";
  profileDone("profileChanged");
  measure({ ...originalData, profile: "power-saver", profiles: ["balanced", "power-saver"] });
  if ($('[data-profile="power-saver"]').getAttribute("aria-pressed") !== "true") return "profile refresh";
  prefs.autoProfiles = true;
  prefs.acProfile = "balanced";
  prefs.batteryProfile = "power-saver";
  manualProfile = false;
  measure({ ...originalData, power: { ...originalData.power, online: true }, profile: "balanced",
    profiles: ["balanced", "power-saver"] });
  measure({ ...originalData, power: { ...originalData.power, online: false }, profile: "balanced",
    profiles: ["balanced", "power-saver"] });
  if (copied !== "profile:power-saver" || !changingProfile) return "automatic profile";
  profileDone("profileChanged");
  prefs.autoProfiles = false;
  go("display");
  showRates(null);
  if ($("#rates button") || !$("#rates").textContent.includes(t("noRates"))) return "no rate provider";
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
  measure(originalData);
  bridge.postMessage = original;
  go("console");
  $('[data-action="clear"]').click();
  if (events.length || !$('[data-action="copy"]').disabled) return "clear";
  go("settings");
  const motion = prefs.motion;
  $('[data-toggle="motion"]').click();
  bridge.postMessage = (message) => {
    copied = message;
  };
  $('[data-toggle="startup"]').click();
  if (copied !== "desktop:startup:on" || prefs.startup !== false) return "autostart request";
  desktopDone({ startup: true, tray: false, alerts: false });
  if (!prefs.startup || $('[data-toggle="startup"]').getAttribute("aria-checked") !== "true") return "autostart state";
  $('[data-toggle="startup"]').click();
  if (copied !== "desktop:startup:off") return "autostart disable";
  desktopDone({ startup: false, tray: false, alerts: false });
  if (prefs.startup) return "autostart reset";
  bridge.postMessage = original;
  if (prefs.motion === motion || $('[data-toggle="motion"]').getAttribute("aria-checked") !== String(!motion))
    return "motion";
  $('[data-toggle="motion"]').click();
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
