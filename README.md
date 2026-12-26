[![Русский](https://img.shields.io/badge/README-Русский-37E5CF?style=flat-square&labelColor=181D22)](README.ru.md)

# MechrevoCenterDistro

An independent Rust control center for MECHREVO laptops running Linux.

**In development · First planned release: 0.1.0 b**

The first public release is planned after monitoring and controls have been verified on supported hardware. Current builds are for development and testing.

- **Target distributions:** Debian, Ubuntu, Fedora and Arch Linux
- **Languages:** English, Russian and Simplified Chinese

## Internal package installation

Install one package for your distribution with the system package manager. It resolves runtime dependencies from configured repositories. Rust and build tools are not required to run the application. Packages are not publicly released yet.

| System | Install from the package directory | Remove |
|---|---|---|
| Debian, Ubuntu | `sudo apt install ./mechrevocenterdistro_*.deb` | `sudo apt remove mechrevocenterdistro` |
| Fedora | `sudo dnf install ./mechrevocenterdistro-*.rpm` | `sudo dnf remove mechrevocenterdistro` |
| Arch Linux, CachyOS | `sudo pacman -U ./mechrevocenterdistro-*.pkg.tar.zst` | `sudo pacman -R mechrevocenterdistro` |

The window runs as a regular user. When a supported charging setting needs administrator privileges, **Authorize and apply** requests system authorization for that operation only. Features depend on drivers and the desktop environment.

## Developer build

Run `sh packaging/build-package.sh` on the target distribution with `dpkg-dev`, `rpm-build` or `base-devel` respectively. Packages go to `target/packages/`. The per-user development install below does not install the system helper.

Install stable Rust, pkg-config, GTK 3 and WebKitGTK 4.1 development files.
Run `cargo build --locked` and `cargo run --locked` from the repository root.

For a read-only report without a desktop session, run `cargo run --locked -- probe` or `~/.local/bin/mechrevo probe` after installation.

Run `sh packaging/install-user.sh` to install or update the app in your desktop menu. Close and reopen it after an update. GTK uses Wayland or X11.

**Apex:** Home, Power and System use Linux data. Available readings depend on the laptop, kernel and drivers. GPU monitoring uses sysfs and optionally NVIDIA NVML for active adapters. Selecting a Linux power profile in Performance requests an immediate system change through PowerProfiles. Controls marked Preview do not change the laptop.

On KDE, Display controls brightness for a single built-in panel through PowerDevil. Refresh rate changes require `kscreen-doctor`, `timeout` and one active display. Select a rate for the current resolution and confirm within 15 seconds, or the app will attempt to restore the previous mode.

Use `Ctrl+K` to search. The terminal icon next to Settings opens the session log.
