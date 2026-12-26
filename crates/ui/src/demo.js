"use strict";
// Volatile preview only. Never persist these values or replay them on hardware.
const sample = {
  graphics: null,
  keyboard: true,
  effect: "static",
  intensity: 80,
  color: "#37e5cf",
  boost: false,
  duration: 5,
  channel: "cpu",
};
const state = { ...sample };
const defaults = { cpu: [15, 20, 30, 42, 60, 78, 95, 100], gpu: [10, 16, 24, 36, 51, 70, 88, 100] };
const curves = { cpu: [...defaults.cpu], gpu: [...defaults.gpu] };
