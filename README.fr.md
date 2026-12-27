<p align="center">
  <img src="assets/mechrevo.svg" width="104" height="104" alt="Logo de MechrevoCenterDistro">
</p>

<h2 align="center">MechrevoCenterDistro</h2>

<p align="center">
  <a href="README.md"><img src="https://img.shields.io/badge/English-25343D" alt="English"></a>
  <a href="README.ru.md"><img src="https://img.shields.io/badge/Русский-25343D" alt="Русский"></a>
  <a href="README.de.md"><img src="https://img.shields.io/badge/Deutsch-25343D" alt="Deutsch"></a>
  <a href="README.es.md"><img src="https://img.shields.io/badge/Español-25343D" alt="Español"></a>
  <a href="README.zh-CN.md"><img src="https://img.shields.io/badge/简体中文-25343D" alt="简体中文"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/Licence-MIT-00796B" alt="Licence MIT"></a>
  <a href="driver/mechrevo_inou.c"><img src="https://img.shields.io/badge/Pilote-GPL--2.0--only-00796B" alt="Pilote du noyau : GPL-2.0-only"></a>
</p>

Un centre de contrôle indépendant pour les ordinateurs portables MECHREVO sous Linux. Changez de mode de performance, ajustez les courbes des ventilateurs et réglez l'éclairage du clavier depuis une seule fenêtre.

Développé et testé sur le **Mechrevo Kuangshi X 2025** avec **Arch Linux · KDE Plasma · Wayland**.

<p align="center">
  <a href="assets/screenshots/fr/home.png"><img src="assets/screenshots/fr/home.png" width="49%" alt="Accueil"></a>
  <a href="assets/screenshots/fr/light.png"><img src="assets/screenshots/fr/light.png" width="49%" alt="Éclairage du clavier"></a><br>
  <a href="assets/screenshots/fr/curve.png"><img src="assets/screenshots/fr/curve.png" width="49%" alt="Refroidissement · Courbe personnalisée"></a>
  <a href="assets/screenshots/fr/settings.png"><img src="assets/screenshots/fr/settings.png" width="49%" alt="Paramètres"></a>
</p>

## Fonctionnalités

- **Surveillance** — suivez les températures du processeur et du GPU, l'utilisation de la mémoire, la vitesse des ventilateurs et l'état de la batterie.
- **Informations système** — consultez les caractéristiques de l'appareil et, à la demande, le numéro de série du portable après autorisation administrateur (il n'est enregistré ni dans les journaux ni dans les rapports).
- **Performances** — changez de mode du portable, désactivez le turbo boost du processeur et modifiez automatiquement le profil d'alimentation Linux lorsque le chargeur est branché ou débranché (profils secteur et batterie distincts).
- **Refroidissement** — modifiez les courbes des ventilateurs du processeur et du GPU, activez le boost du ventilateur ou revenez au contrôle automatique.
- **Affichage** — réglez la luminosité via KDE PowerDevil ou le rétroéclairage standard Linux, modifiez la fréquence de rafraîchissement dans KDE Plasma avec KScreen, ou passez entre graphismes hybrides et discrets.
- **Clavier** — choisissez les couleurs RGB, la luminosité et les effets, et activez ou désactivez les verrouillages Fn et Win.
- **Contrôles rapides** — activez ou désactivez le pavé tactile dans KDE Plasma, ainsi que le microphone et la caméra.
- **Zone de notification** — démarrez réduit dans la zone de notification à la connexion (si le bureau en fournit une) et restaurez la fenêtre depuis l'icône.
- **Affichage à l'écran (OSD)** — appuyez sur la touche dédiée du châssis pour changer de mode de performance OEM. Une notification affiche le nouveau mode même lorsque la fenêtre principale est fermée.
- **Paramètres BIOS avancés** — affichez ou masquez le menu *CPU Advanced Performance Settings* dans le BIOS après un redémarrage.

## Installation

Pour Debian, Ubuntu et Fedora, téléchargez le paquet depuis les [Releases](https://github.com/Matvel007/MechrevoCenterDistro/releases) et exécutez la commande dans le dossier de téléchargement.

| Système | Installation |
|---|---|
| Arch Linux / CachyOS | [AUR](https://aur.archlinux.org/packages/mechrevocenterdistro) · `yay -S mechrevocenterdistro` |
| Debian 13 | `sudo apt install ./mechrevocenterdistro_*_debian13_amd64.deb` |
| Ubuntu 24.04 | `sudo apt install ./mechrevocenterdistro_*_ubuntu24.04_amd64.deb` |
| Fedora 44 | `sudo dnf install ./mechrevocenterdistro-*.fc44.x86_64.rpm` |

Installez les en-têtes du noyau correspondants avant le paquet, puis redémarrez. Sur du matériel compatible, le service OEM charge automatiquement le pilote INOU. En cas de problème, utilisez **Console → Exporter le diagnostic**.

## Licence

L'application et le code utilisateur sont distribués sous **licence MIT** — voir [LICENSE](LICENSE).

Le module noyau Linux `mechrevo_inou` (sources dans `driver/` et `crates/oem/driver/`) est distribué sous **GPL-2.0-only** — voir les en-têtes SPDX dans les sources du pilote.

---

<p align="center">Réalisé avec l'aide de GPT-Astra 6.3 et DeepSeek Dlash 4.1 1214 ❤️</p>
