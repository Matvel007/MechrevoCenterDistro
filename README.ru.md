<p align="center">
  <img src="assets/mechrevo.svg" width="104" height="104" alt="Логотип MechrevoCenterDistro">
</p>

<h2 align="center">MechrevoCenterDistro</h2>

<p align="center">
  <a href="README.md"><img src="https://img.shields.io/badge/English-25343D" alt="English"></a>
  <a href="README.de.md"><img src="https://img.shields.io/badge/Deutsch-25343D" alt="Deutsch"></a>
  <a href="README.es.md"><img src="https://img.shields.io/badge/Español-25343D" alt="Español"></a>
  <a href="README.fr.md"><img src="https://img.shields.io/badge/Français-25343D" alt="Français"></a>
  <a href="README.zh-CN.md"><img src="https://img.shields.io/badge/简体中文-25343D" alt="简体中文"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/Лицензия-MIT-00796B" alt="Лицензия MIT"></a>
  <a href="driver/mechrevo_inou.c"><img src="https://img.shields.io/badge/Драйвер-GPL--2.0--only-00796B" alt="Драйвер: GPL-2.0-only"></a>
</p>

Независимый центр управления ноутбуками MECHREVO под Linux. В одном окне можно сменить режим работы, настроить кривые вентиляторов и подсветку клавиатуры.

Приложение разработано и протестировано на **Mechrevo Kuangshi X 2025** с **Arch Linux · KDE Plasma · Wayland**.

<p align="center">
  <a href="assets/screenshots/ru/home.png"><img src="assets/screenshots/ru/home.png" width="49%" alt="Главная"></a>
  <a href="assets/screenshots/ru/light.png"><img src="assets/screenshots/ru/light.png" width="49%" alt="Подсветка клавиатуры"></a><br>
  <a href="assets/screenshots/ru/curve.png"><img src="assets/screenshots/ru/curve.png" width="49%" alt="Охлаждение · Своя кривая"></a>
  <a href="assets/screenshots/ru/settings.png"><img src="assets/screenshots/ru/settings.png" width="49%" alt="Настройки"></a>
</p>

## Возможности

- **Мониторинг** — температура процессора и видеокарты, загрузка памяти, обороты вентиляторов и износ батареи.
- **Сведения о системе** — характеристики устройства и серийный номер по кнопке после подтверждения администратора (он не записывается в журналы и отчёт).
- **Производительность** — переключение режимов ноутбука, отключение турбо-разгона процессора и автоматическая смена профиля производительности Linux при подключении и отключении зарядного устройства (отдельные профили для сети и батареи).
- **Охлаждение** — свои кривые вентиляторов для CPU и GPU, максимальный обдув и возврат к автоматике.
- **Экран** — яркость через KDE PowerDevil или стандартную подсветку Linux, частота обновления в KDE Plasma с KScreen, выбор между гибридным режимом и дискретной видеокартой.
- **Клавиатура** — цвет, яркость и эффекты RGB-подсветки, блокировка клавиш Fn и Win.
- **Быстрый доступ** — тачпад в KDE Plasma, а также микрофон и камера.
- **Трей** — запуск свёрнутым в трей при входе в систему (если рабочий стол поддерживает трей) и возврат окна по значку.
- **Экранная индикация (OSD)** — переключайте фирменные режимы производительности (OEM) отдельной кнопкой на корпусе. Всплывающий индикатор покажет новый режим даже при закрытом окне приложения.
- **Расширенные настройки BIOS** — можно показать или скрыть раздел *CPU Advanced Performance Settings*. Изменение вступит в силу после перезагрузки.

## Установка

Для Debian, Ubuntu и Fedora скачайте пакет из [релизов](https://github.com/Matvel007/MechrevoCenterDistro/releases) и выполните команду в папке загрузки.

| Система | Установка |
|---|---|
| Arch Linux / CachyOS | [AUR](https://aur.archlinux.org/packages/mechrevocenterdistro) · `yay -S mechrevocenterdistro` |
| Debian 13 | `sudo apt install ./mechrevocenterdistro_*_debian13_amd64.deb` |
| Ubuntu 24.04 | `sudo apt install ./mechrevocenterdistro_*_ubuntu24.04_amd64.deb` |
| Fedora 44 | `sudo dnf install ./mechrevocenterdistro-*.fc44.x86_64.rpm` |

Перед установкой пакета установите заголовочные файлы своего ядра, затем перезагрузите ноутбук. На совместимом оборудовании служба OEM загрузит драйвер INOU автоматически. При сбое откройте **Консоль → Экспорт диагностики**.

## Лицензия

Приложение и код в пространстве пользователя распространяются по лицензии **MIT** — см. [LICENSE](LICENSE).

Модуль ядра Linux `mechrevo_inou` (исходники в `driver/` и `crates/oem/driver/`) распространяется по лицензии **GPL-2.0-only** — см. SPDX-заголовки в исходниках драйвера.

---

<p align="center">Сделано с помощью GPT-Astra 6.3 и DeepSeek Dlash 4.1 1214 ❤️</p>
