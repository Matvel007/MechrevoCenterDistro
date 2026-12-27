<p align="center">
  <img src="assets/mechrevo.svg" width="104" height="104" alt="Logotipo de MechrevoCenterDistro">
</p>

<h2 align="center">MechrevoCenterDistro</h2>

<p align="center">
  <a href="README.md"><img src="https://img.shields.io/badge/English-25343D" alt="English"></a>
  <a href="README.ru.md"><img src="https://img.shields.io/badge/Русский-25343D" alt="Русский"></a>
  <a href="README.de.md"><img src="https://img.shields.io/badge/Deutsch-25343D" alt="Deutsch"></a>
  <a href="README.fr.md"><img src="https://img.shields.io/badge/Français-25343D" alt="Français"></a>
  <a href="README.zh-CN.md"><img src="https://img.shields.io/badge/简体中文-25343D" alt="简体中文"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/Licencia-MIT-00796B" alt="Licencia MIT"></a>
  <a href="driver/mechrevo_inou.c"><img src="https://img.shields.io/badge/Controlador-GPL--2.0--only-00796B" alt="Controlador del núcleo: GPL-2.0-only"></a>
</p>

Un centro de control independiente para portátiles MECHREVO en Linux. Cambia de modo de rendimiento, ajusta las curvas de los ventiladores y controla la iluminación del teclado desde una sola ventana.

Desarrollado y probado en el **Mechrevo Kuangshi X 2025** con **Arch Linux · KDE Plasma · Wayland**.

<p align="center">
  <a href="assets/screenshots/es/home.png"><img src="assets/screenshots/es/home.png" width="49%" alt="Inicio"></a>
  <a href="assets/screenshots/es/light.png"><img src="assets/screenshots/es/light.png" width="49%" alt="Iluminación del teclado"></a><br>
  <a href="assets/screenshots/es/curve.png"><img src="assets/screenshots/es/curve.png" width="49%" alt="Refrigeración · Curva personalizada"></a>
  <a href="assets/screenshots/es/settings.png"><img src="assets/screenshots/es/settings.png" width="49%" alt="Ajustes"></a>
</p>

## Funciones

- **Monitorización** — consulta las temperaturas de CPU y GPU, el uso de memoria, la velocidad de los ventiladores y el estado de la batería.
- **Información del sistema** — consulta las especificaciones del dispositivo y, cuando lo pidas, el número de serie del portátil tras la autorización del administrador (no se guarda en registros ni informes).
- **Rendimiento** — cambia entre los modos del portátil, desactiva el turbo boost de la CPU y cambia automáticamente el perfil de energía de Linux al conectar o desconectar el cargador (perfiles independientes para corriente y batería).
- **Refrigeración** — edita las curvas de los ventiladores de CPU y GPU, activa el impulso del ventilador o vuelve al control automático.
- **Pantalla** — ajusta el brillo mediante KDE PowerDevil o la retroiluminación estándar de Linux, cambia la frecuencia de actualización en KDE Plasma con KScreen o elige entre gráficos híbridos y dedicados.
- **Teclado** — elige colores RGB, brillo y efectos, y activa o desactiva el bloqueo de Fn y Win.
- **Controles rápidos** — activa o desactiva el panel táctil en KDE Plasma, además del micrófono y la cámara.
- **Bandeja** — inicia minimizado en la bandeja del sistema al entrar (si el escritorio dispone de bandeja) y restaura la ventana desde el icono.
- **Indicador en pantalla (OSD)** — pulsa el botón dedicado del chasis para cambiar entre los modos de rendimiento OEM. Un aviso muestra el nuevo modo incluso con la ventana principal cerrada.
- **Ajustes avanzados del BIOS** — muestra u oculta el menú *CPU Advanced Performance Settings* en la BIOS tras reiniciar.

## Instalación

Para Debian, Ubuntu y Fedora, descarga el paquete desde [Releases](https://github.com/Matvel007/MechrevoCenterDistro/releases) y ejecuta el comando en la carpeta de descargas.

| Sistema | Instalación |
|---|---|
| Arch Linux / CachyOS | [AUR](https://aur.archlinux.org/packages/mechrevocenterdistro) · `yay -S mechrevocenterdistro` |
| Debian 13 | `sudo apt install ./mechrevocenterdistro_*_debian13_amd64.deb` |
| Ubuntu 24.04 | `sudo apt install ./mechrevocenterdistro_*_ubuntu24.04_amd64.deb` |
| Fedora 44 | `sudo dnf install ./mechrevocenterdistro-*.fc44.x86_64.rpm` |

Instala las cabeceras del núcleo correspondientes antes del paquete y reinicia después. En hardware compatible, el servicio OEM carga el controlador INOU automáticamente. Para informar de un problema, usa **Consola → Exportar diagnóstico**.

## Licencia

La aplicación y el código de espacio de usuario se distribuyen bajo la **Licencia MIT** — consulta [LICENSE](LICENSE).

El módulo del núcleo Linux `mechrevo_inou` (código en `driver/` y `crates/oem/driver/`) se distribuye bajo **GPL-2.0-only** — consulta las cabeceras SPDX en las fuentes del controlador.

---

<p align="center">Creado con la ayuda de GPT-Astra 6.3 y DeepSeek Dlash 4.1 1214 ❤️</p>
