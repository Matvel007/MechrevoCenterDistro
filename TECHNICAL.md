<p align="center">
  <a href="TECHNICAL.ru.md"><img src="https://img.shields.io/badge/Русский-25343D" alt="Русский"></a>
  <a href="TECHNICAL.zh-CN.md"><img src="https://img.shields.io/badge/简体中文-25343D" alt="简体中文"></a>
  <a href="README.md"><img src="https://img.shields.io/badge/README-00796B" alt="README"></a>
</p>

# Technical guide

## Build and run

Install stable Rust with Cargo, `pkg-config`, and development files for GTK 3, WebKitGTK 4.1 and gtk-layer-shell. From the repository root:

```sh
cargo build --locked --workspace
cargo run --locked -p mechrevo --bin mechrevo
```

For a read-only hardware report without a graphical session:

```sh
cargo run --locked -p mechrevo --bin mechrevo -- probe
```

`sh packaging/install-user.sh` adds the app and on-screen display to your user account. Quit the app from the tray and reopen it after updating. This installation does not install the kernel module, system service or privileged helpers.

## Distribution packages

Packages are internal builds. Arch-based CachyOS is the hardware test environment. Installation on Debian, Ubuntu and Fedora has not been verified.

On a packaging-enabled checkout, run `sh packaging/build-package.sh` on the target distribution with `dpkg-dev`, `rpm-build` or `base-devel` installed. Output goes to `target/packages/`. Run the matching command from a directory containing just the package version you want.

| Distribution | Install | Remove |
|---|---|---|
| Debian / Ubuntu | `sudo apt install ./mechrevocenterdistro_*.deb` | `sudo apt remove mechrevocenterdistro` |
| Fedora | `sudo dnf install ./mechrevocenterdistro-*.rpm` | `sudo dnf remove mechrevocenterdistro` |
| Arch Linux / CachyOS | `sudo pacman -U ./mechrevocenterdistro-*.pkg.tar.zst` | `sudo pacman -R mechrevocenterdistro` |

## Hardware and desktop integration

Run the app as a regular user. Supported operations can request authorization through polkit. The INOU driver requires compatible hardware and matching kernel headers for DKMS builds.

KDE Plasma provides brightness through PowerDevil, touchpad controls through KWin and refresh rates through `kscreen-doctor`. Confirm a new refresh rate within 15 seconds or the app will try to restore the previous mode. Graphics routing changes require a reboot.

The OSD runs independently of the main window. It reads the current OEM mode from `mechrevo-oem.service` and shows a pop-up when you switch modes with the chassis button. On Wayland, the compositor must support `zwlr_layer_shell_v1`.

On supported firmware, the advanced BIOS switch only changes the visibility of *CPU Advanced Performance Settings*. Reboot and enter BIOS to check the menu. The switch does not change CPU parameters.

## Source map

| Directory | Contents |
|---|---|
| [crates/ui](crates/ui) | GTK window, WebKit interface, settings and diagnostics |
| [crates/linux](crates/linux) | Hardware discovery, sensors and system helpers |
| [crates/oem](crates/oem) | OEM service and on-screen display |
| [driver](driver) | INOU kernel module and DKMS configuration |
| [locales](locales) | English, Russian and Simplified Chinese translations |
| [packaging](packaging) | Installation scripts and package definitions |

The application uses the [MIT License](LICENSE). The INOU kernel driver in `driver/` and `crates/oem/driver/` uses [GPL-2.0-only](https://spdx.org/licenses/GPL-2.0-only.html), as marked in its source files.
