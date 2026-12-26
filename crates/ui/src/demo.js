"use strict";
// Volatile preview only. Never persist these values or replay them on hardware.
const sample = {
  graphics: null,
  keyboard: true,
  effect: "static",
  intensity: 80,
  color: "#37e5cf",
};
const state = { ...sample };
