<p align="center">
  <a href="TECHNICAL.md"><img src="https://img.shields.io/badge/English-25343D" alt="English"></a>
  <a href="TECHNICAL.ru.md"><img src="https://img.shields.io/badge/Русский-25343D" alt="Русский"></a>
  <a href="README.zh-CN.md"><img src="https://img.shields.io/badge/README-00796B" alt="中文 README"></a>
</p>

# 技术指南

## 构建与运行

请安装稳定版 Rust 和 Cargo、`pkg-config`，以及 GTK 3、WebKitGTK 4.1 和 gtk-layer-shell 的开发包。在仓库根目录下运行：

```sh
cargo build --locked --workspace
cargo run --locked -p mechrevo --bin mechrevo
```

无需启动图形桌面即可运行以下命令，生成硬件报告。该命令只读取信息，不会更改硬件设置。

```sh
cargo run --locked -p mechrevo --bin mechrevo -- probe
```

运行 `sh packaging/install-user.sh` 可为当前用户安装应用和屏幕提示组件（OSD）。更新后，请通过系统托盘菜单退出应用，然后重新启动。该脚本不会安装内核模块、系统服务或需要特权的辅助程序。

## 发行版软件包

目前的软件包仅供内部测试。实机测试环境为基于 Arch Linux 的 CachyOS。尚未在 Debian、Ubuntu 和 Fedora 上验证安装流程。

如果当前源码版本已启用打包功能，请在目标发行版上安装相应工具：Debian 和 Ubuntu 使用 `dpkg-dev`，Fedora 使用 `rpm-build`，Arch Linux 使用 `base-devel`。运行 `sh packaging/build-package.sh` 后，软件包会生成在 `target/packages/` 目录中。安装前，请确保当前目录中只有需要安装的那个版本。

| 发行版 | 安装 | 卸载 |
|---|---|---|
| Debian / Ubuntu | `sudo apt install ./mechrevocenterdistro_*.deb` | `sudo apt remove mechrevocenterdistro` |
| Fedora | `sudo dnf install ./mechrevocenterdistro-*.rpm` | `sudo dnf remove mechrevocenterdistro` |
| Arch Linux / CachyOS | `sudo pacman -U ./mechrevocenterdistro-*.pkg.tar.zst` | `sudo pacman -R mechrevocenterdistro` |

## 硬件与桌面环境集成

请以普通用户身份运行应用。部分操作可能会通过 polkit 请求授权。INOU 驱动需要兼容的硬件，通过 DKMS 构建时还需要与目标内核版本匹配的头文件。

在 KDE Plasma 中，应用通过 PowerDevil 调节亮度，通过 KWin 控制触控板，通过 `kscreen-doctor` 切换刷新率。请在 15 秒内确认新刷新率，否则应用会尝试恢复原来的显示模式。切换混合显卡和独显直连模式后需要重启。

屏幕提示组件（OSD）独立于主窗口运行。它从 `mechrevo-oem.service` 获取当前 OEM 性能模式，在用户按下机身专用按键切换模式时弹出提示。在 Wayland 下，合成器需要支持 `zwlr_layer_shell_v1`。

在支持此功能的固件上，BIOS 高级设置开关仅控制 *CPU Advanced Performance Settings*（CPU 高级性能设置）菜单的显示与隐藏，不会更改处理器参数。重启笔记本并进入 BIOS 即可查看结果。

## 项目结构

| 目录 | 内容 |
|---|---|
| [crates/ui](crates/ui) | GTK 窗口、WebKit 界面、设置和诊断 |
| [crates/linux](crates/linux) | 硬件检测、传感器和系统辅助程序 |
| [crates/oem](crates/oem) | OEM 服务和屏幕提示组件 |
| [driver](driver) | INOU 内核模块和 DKMS 配置 |
| [locales](locales) | 英语、俄语和简体中文翻译 |
| [packaging](packaging) | 安装脚本和打包配置 |

应用采用 [MIT 许可证](LICENSE)。根据源文件中的声明，`driver/` 和 `crates/oem/driver/` 中的 INOU 内核驱动采用 [GPL-2.0-only](https://spdx.org/licenses/GPL-2.0-only.html) 许可证。
