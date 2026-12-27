<p align="center">
  <img src="assets/mechrevo.svg" width="104" height="104" alt="MechrevoCenterDistro 标志">
</p>

<h2 align="center">MechrevoCenterDistro</h2>

<p align="center">
  <a href="README.md"><img src="https://img.shields.io/badge/English-25343D" alt="English"></a>
  <a href="README.ru.md"><img src="https://img.shields.io/badge/Русский-25343D" alt="Русский"></a>
  <a href="README.de.md"><img src="https://img.shields.io/badge/Deutsch-25343D" alt="Deutsch"></a>
  <a href="README.es.md"><img src="https://img.shields.io/badge/Español-25343D" alt="Español"></a>
  <a href="README.fr.md"><img src="https://img.shields.io/badge/Français-25343D" alt="Français"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/许可证-MIT-00796B" alt="MIT 许可证"></a>
  <a href="driver/mechrevo_inou.c"><img src="https://img.shields.io/badge/驱动-GPL--2.0--only-00796B" alt="内核驱动：GPL-2.0-only"></a>
</p>

专为运行 Linux 的机械革命（MECHREVO）笔记本电脑开发的第三方控制中心。在同一个窗口中即可切换性能模式、调整风扇曲线和设置键盘灯效。

开发和测试使用的是 **Mechrevo Kuangshi X 2025（机械革命旷世 X 2025）**，系统环境为 **Arch Linux · KDE Plasma · Wayland**。

<p align="center">
  <a href="assets/screenshots/zh-CN/home.png"><img src="assets/screenshots/zh-CN/home.png" width="49%" alt="主页"></a>
  <a href="assets/screenshots/zh-CN/light.png"><img src="assets/screenshots/zh-CN/light.png" width="49%" alt="键盘灯光"></a><br>
  <a href="assets/screenshots/zh-CN/curve.png"><img src="assets/screenshots/zh-CN/curve.png" width="49%" alt="散热 · 自定义风扇曲线"></a>
  <a href="assets/screenshots/zh-CN/settings.png"><img src="assets/screenshots/zh-CN/settings.png" width="49%" alt="设置"></a>
</p>

## 主要功能

- **硬件监控** — 查看 CPU 和 GPU 温度、内存占用、风扇转速及电池健康状况。
- **系统信息** — 查看设备信息，并可在管理员授权后按需显示笔记本序列号（不会写入日志或报告）。
- **性能管理** — 切换笔记本性能模式、关闭 CPU 睿频加速，并在接通或断开电源时自动切换 Linux 电源配置（可分别设置交流电和电池配置）。
- **散热控制** — 分别调整 CPU 和 GPU 风扇曲线，开启全速散热或恢复自动控制。
- **显示设置** — 通过 KDE PowerDevil 或 Linux 标准背光调节亮度，在装有 KScreen 的 KDE Plasma 中更改刷新率，或在混合显卡与独显直连模式之间切换。
- **键盘设置** — 自定义 RGB 背光颜色、亮度和灯效，切换 Fn 锁和 Win 键锁。
- **快捷控制** — 在 KDE Plasma 中开关触控板，以及开关麦克风和摄像头。
- **托盘** — 登录时最小化到系统托盘启动（需要桌面提供托盘），并可点击图标恢复窗口。
- **屏幕提示（OSD）** — 按下机身上的专用按键切换厂商预设的性能模式（OEM）时，屏幕会弹出提示，显示当前模式。关闭主窗口后仍可使用。
- **BIOS 高级设置** — 可显示或隐藏 BIOS 中的 *CPU Advanced Performance Settings*（CPU 高级性能设置）菜单，重启后生效。

## 安装

Debian、Ubuntu 和 Fedora 用户请从[发布页面](https://github.com/Matvel007/MechrevoCenterDistro/releases)下载软件包，在下载目录中运行对应命令。

| 系统 | 安装命令 |
|---|---|
| Arch Linux / CachyOS | [AUR](https://aur.archlinux.org/packages/mechrevocenterdistro) · `yay -S mechrevocenterdistro` |
| Debian 13 | `sudo apt install ./mechrevocenterdistro_*_debian13_amd64.deb` |
| Ubuntu 24.04 | `sudo apt install ./mechrevocenterdistro_*_ubuntu24.04_amd64.deb` |
| Fedora 44 | `sudo dnf install ./mechrevocenterdistro-*.fc44.x86_64.rpm` |

请先安装与内核匹配的头文件，安装软件包后重启。在兼容设备上，OEM 服务会自动加载 INOU 驱动。遇到问题时，可在**控制台 → 导出诊断信息**中收集日志。

## 许可证

应用及用户空间代码采用 **MIT 许可证**，详见 [LICENSE](LICENSE)。

`mechrevo_inou` Linux 内核模块（源码位于 `driver/` 和 `crates/oem/driver/`）采用 **GPL-2.0-only 许可证**，详见驱动源码中的 SPDX 声明。

---

<p align="center">本项目在 GPT-Astra 6.3 和 DeepSeek Dlash 4.1 1214 的协助下完成 ❤️</p>
