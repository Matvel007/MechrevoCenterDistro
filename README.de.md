<p align="center">
  <img src="assets/mechrevo.svg" width="104" height="104" alt="MechrevoCenterDistro-Logo">
</p>

<h2 align="center">MechrevoCenterDistro</h2>

<p align="center">
  <a href="README.md"><img src="https://img.shields.io/badge/English-25343D" alt="English"></a>
  <a href="README.ru.md"><img src="https://img.shields.io/badge/Русский-25343D" alt="Русский"></a>
  <a href="README.es.md"><img src="https://img.shields.io/badge/Español-25343D" alt="Español"></a>
  <a href="README.fr.md"><img src="https://img.shields.io/badge/Français-25343D" alt="Français"></a>
  <a href="README.zh-CN.md"><img src="https://img.shields.io/badge/简体中文-25343D" alt="简体中文"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/Lizenz-MIT-00796B" alt="Lizenz MIT"></a>
  <a href="driver/mechrevo_inou.c"><img src="https://img.shields.io/badge/Treiber-GPL--2.0--only-00796B" alt="Kernel-Treiber: GPL-2.0-only"></a>
</p>

Ein unabhängiges Linux-Kontrollzentrum für MECHREVO-Notebooks. Performance-Modi wechseln, Lüfterkurven anpassen und die Tastaturbeleuchtung in einem Fenster steuern.

Entwickelt und getestet auf dem **Mechrevo Kuangshi X 2025** mit **Arch Linux · KDE Plasma · Wayland**.

<p align="center">
  <a href="assets/screenshots/de/home.png"><img src="assets/screenshots/de/home.png" width="49%" alt="Startseite"></a>
  <a href="assets/screenshots/de/light.png"><img src="assets/screenshots/de/light.png" width="49%" alt="Tastaturbeleuchtung"></a><br>
  <a href="assets/screenshots/de/curve.png"><img src="assets/screenshots/de/curve.png" width="49%" alt="Kühlung · Eigene Kurve"></a>
  <a href="assets/screenshots/de/settings.png"><img src="assets/screenshots/de/settings.png" width="49%" alt="Einstellungen"></a>
</p>

## Funktionen

- **Überwachung** — CPU- und GPU-Temperaturen, Speicherbelegung, Lüfterdrehzahlen und Akkuzustand im Blick.
- **Systeminformationen** — Gerätedaten anzeigen und auf Anfrage die Seriennummer des Notebooks nach Administratorbestätigung abrufen (sie wird nicht in Protokolle oder Berichte geschrieben).
- **Leistung** — Laptop-Modi wechseln, CPU-Turbo-Boost deaktivieren und das Linux-Energieprofil automatisch wechseln, wenn das Netzteil angeschlossen oder getrennt wird (separate Profile für Netz- und Akkubetrieb).
- **Kühlung** — Lüfterkurven für CPU und GPU bearbeiten, Lüfter-Boost aktivieren oder zur automatischen Steuerung zurückkehren.
- **Anzeige** — Helligkeit über KDE PowerDevil oder die Standard-Hintergrundbeleuchtung von Linux, Bildwiederholrate in KDE Plasma mit KScreen oder Wechsel zwischen hybrider und dedizierter Grafik.
- **Tastatur** — RGB-Farben, Helligkeit und Effekte wählen sowie Fn- und Win-Sperre umschalten.
- **Schnellzugriff** — Touchpad in KDE Plasma sowie Mikrofon und Kamera ein- oder ausschalten.
- **Infobereich** — beim Anmelden minimiert im Infobereich starten (sofern die Arbeitsumgebung einen Infobereich bietet) und das Fenster über das Symbol wiederherstellen.
- **Bildschirmanzeige (OSD)** — mit der eigenen Taste am Gehäuse zwischen den OEM-Leistungsmodi wechseln. Ein Pop-up zeigt den neuen Modus auch bei geschlossenem Hauptfenster.
- **Erweiterte BIOS-Einstellungen** — das Menü *CPU Advanced Performance Settings* im BIOS nach einem Neustart ein- oder ausblenden.

## Installation

Für Debian, Ubuntu und Fedora lade das Paket aus den [Releases](https://github.com/Matvel007/MechrevoCenterDistro/releases) herunter und führe den Befehl im Download-Ordner aus.

| System | Installation |
|---|---|
| Arch Linux / CachyOS | [AUR](https://aur.archlinux.org/packages/mechrevocenterdistro) · `yay -S mechrevocenterdistro` |
| Debian 13 | `sudo apt install ./mechrevocenterdistro_*_debian13_amd64.deb` |
| Ubuntu 24.04 | `sudo apt install ./mechrevocenterdistro_*_ubuntu24.04_amd64.deb` |
| Fedora 44 | `sudo dnf install ./mechrevocenterdistro-*.fc44.x86_64.rpm` |

Installiere vor dem Paket die passenden Kernel-Header und starte danach neu. Auf kompatibler Hardware lädt der OEM-Dienst den INOU-Treiber automatisch. Bei Problemen hilft **Konsole → Diagnose exportieren**.

## Lizenz

Die Anwendung und der Userspace-Code stehen unter der **MIT-Lizenz** — siehe [LICENSE](LICENSE).

Das Linux-Kernelmodul `mechrevo_inou` (Quellen in `driver/` und `crates/oem/driver/`) steht unter **GPL-2.0-only** — siehe die SPDX-Header in den Treiberquellen.

---

<p align="center">Mit Unterstützung von GPT-Astra 6.3 und DeepSeek Dlash 4.1 1214 erstellt ❤️</p>
