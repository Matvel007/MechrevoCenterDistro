<p align="center">
  <img src="assets/mechrevo.svg" width="104" height="104" alt="MechrevoCenterDistro logo">
</p>

<h2 align="center">MechrevoCenterDistro</h2>

<p align="center">
  <a href="README.ru.md"><img src="https://img.shields.io/badge/Русский-25343D" alt="Русский"></a>
  <a href="README.de.md"><img src="https://img.shields.io/badge/Deutsch-25343D" alt="Deutsch"></a>
  <a href="README.es.md"><img src="https://img.shields.io/badge/Español-25343D" alt="Español"></a>
  <a href="README.fr.md"><img src="https://img.shields.io/badge/Français-25343D" alt="Français"></a>
  <a href="README.zh-CN.md"><img src="https://img.shields.io/badge/简体中文-25343D" alt="简体中文"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-00796B" alt="License: MIT"></a>
  <a href="driver/mechrevo_inou.c"><img src="https://img.shields.io/badge/Driver-GPL--2.0--only-00796B" alt="Kernel driver: GPL-2.0-only"></a>
</p>

An independent Linux control center for MECHREVO laptops. Switch performance modes, tune fan curves and adjust keyboard lighting from one window.

Developed and tested on the **Mechrevo Kuangshi X 2025** running **Arch Linux · KDE Plasma · Wayland**.

<p align="center">
  <a href="assets/screenshots/en/home.png"><img src="assets/screenshots/en/home.png" width="49%" alt="Home"></a>
  <a href="assets/screenshots/en/light.png"><img src="assets/screenshots/en/light.png" width="49%" alt="Keyboard lighting"></a><br>
  <a href="assets/screenshots/en/curve.png"><img src="assets/screenshots/en/curve.png" width="49%" alt="Cooling · Custom curve"></a>
  <a href="assets/screenshots/en/settings.png"><img src="assets/screenshots/en/settings.png" width="49%" alt="Settings"></a>
</p>

## Features

- **Monitoring** — track CPU and GPU temperatures, memory usage, fan speeds and battery health.
- **System information** — view device specifications and, on demand, the laptop serial number after administrator authorization (it is not written to logs or reports).
- **Performance** — switch laptop modes, disable CPU turbo boost and automatically change the Linux power profile when the charger is connected or disconnected (separate AC and battery profiles).
- **Cooling** — edit CPU and GPU fan curves, enable Fan Boost or return to automatic control.
- **Display** — adjust brightness via KDE PowerDevil or the standard Linux backlight, change the refresh rate in KDE Plasma with KScreen, or switch between hybrid and dedicated graphics.
- **Keyboard** — choose RGB colors, brightness and effects, and toggle Fn Lock and Win Lock.
- **Quick controls** — toggle the touchpad in KDE Plasma, plus the microphone and camera.
- **Tray** — start minimized in the system tray at login (where the desktop provides one) and restore the window from the icon.
- **On-screen display (OSD)** — press the dedicated button on the chassis to switch OEM performance modes. A pop-up shows the new mode even when the main window is closed.
- **Advanced BIOS settings** — show or hide the *CPU Advanced Performance Settings* menu in the BIOS after a reboot.

## Installation

For Debian, Ubuntu and Fedora, download the package from [Releases](https://github.com/Matvel007/MechrevoCenterDistro/releases) and run the command in the download folder.

| System | Install |
|---|---|
| Arch Linux / CachyOS | [AUR](https://aur.archlinux.org/packages/mechrevocenterdistro) · `yay -S mechrevocenterdistro` |
| Debian 13 | `sudo apt install ./mechrevocenterdistro_*_debian13_amd64.deb` |
| Ubuntu 24.04 | `sudo apt install ./mechrevocenterdistro_*_ubuntu24.04_amd64.deb` |
| Fedora 44 | `sudo dnf install ./mechrevocenterdistro-*.fc44.x86_64.rpm` |

Install matching kernel headers before the package, then reboot. The OEM service loads the INOU driver automatically on compatible hardware. To report a problem, use **Console → Export diagnostics**.

## License

The application and userspace code are licensed under the **MIT License** — see [LICENSE](LICENSE).

The `mechrevo_inou` Linux kernel module (sources in `driver/` and `crates/oem/driver/`) is licensed under **GPL-2.0-only** — see the SPDX headers in the driver sources.

---

<p align="center">Made with the help of GPT-Astra 6.3 and DeepSeek Dlash 4.1 1214 ❤️</p>
