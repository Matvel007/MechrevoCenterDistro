<p align="center">
  <a href="TECHNICAL.md"><img src="https://img.shields.io/badge/English-25343D" alt="English"></a>
  <a href="TECHNICAL.zh-CN.md"><img src="https://img.shields.io/badge/简体中文-25343D" alt="简体中文"></a>
  <a href="README.ru.md"><img src="https://img.shields.io/badge/README-00796B" alt="README на русском"></a>
</p>

# Техническое руководство

## Сборка и запуск

Установите стабильную версию Rust с Cargo, `pkg-config` и пакеты для разработки GTK 3, WebKitGTK 4.1 и gtk-layer-shell. В корне репозитория выполните:

```sh
cargo build --locked --workspace
cargo run --locked -p mechrevo --bin mechrevo
```

Для отчёта об оборудовании без графического сеанса выполните команду ниже. Она только считывает данные.

```sh
cargo run --locked -p mechrevo --bin mechrevo -- probe
```

Скрипт `sh packaging/install-user.sh` устанавливает приложение и экранный индикатор (OSD) для текущего пользователя. После обновления выйдите из приложения через меню в трее и запустите его снова. Скрипт не устанавливает модуль ядра, системную службу и вспомогательные программы, которым нужны повышенные права.

## Пакеты для дистрибутивов

Пакеты предназначены для внутреннего тестирования. На ноутбуке для испытаний используется CachyOS на базе Arch Linux. Установка в Debian, Ubuntu и Fedora пока не проверена.

Если в вашей версии проекта включена сборка пакетов, установите `dpkg-dev` для Debian и Ubuntu, `rpm-build` для Fedora или `base-devel` для Arch Linux. В целевом дистрибутиве запустите `sh packaging/build-package.sh`. Готовые пакеты появятся в `target/packages/`. Для установки перейдите в каталог, где лежит только нужная версия пакета.

| Дистрибутив | Установка | Удаление |
|---|---|---|
| Debian / Ubuntu | `sudo apt install ./mechrevocenterdistro_*.deb` | `sudo apt remove mechrevocenterdistro` |
| Fedora | `sudo dnf install ./mechrevocenterdistro-*.rpm` | `sudo dnf remove mechrevocenterdistro` |
| Arch Linux / CachyOS | `sudo pacman -U ./mechrevocenterdistro-*.pkg.tar.zst` | `sudo pacman -R mechrevocenterdistro` |

## Оборудование и рабочее окружение

Запускайте приложение от обычного пользователя. Для отдельных действий система может запросить авторизацию через polkit. Драйверу INOU нужно совместимое оборудование, а для сборки через DKMS — заголовочные файлы соответствующей версии ядра.

В KDE Plasma яркостью управляет PowerDevil, тачпадом — KWin, частотой обновления — `kscreen-doctor`. Подтвердите новую частоту в течение 15 секунд, иначе приложение попытается вернуть прежний режим. Для переключения между гибридной графикой и дискретной видеокартой нужна перезагрузка.

Экранный индикатор (OSD) работает независимо от главного окна. Он получает текущий OEM-режим от `mechrevo-oem.service` и показывает его при переключении кнопкой на корпусе. В сеансе Wayland композитор должен поддерживать `zwlr_layer_shell_v1`.

Если прошивка поддерживает эту функцию, переключатель расширенных настроек BIOS меняет только видимость раздела *CPU Advanced Performance Settings*. Чтобы проверить результат, перезагрузите ноутбук и войдите в BIOS. Параметры процессора при этом не меняются.

## Структура проекта

| Каталог | Содержимое |
|---|---|
| [crates/ui](crates/ui) | Окно GTK, интерфейс WebKit, настройки и диагностика |
| [crates/linux](crates/linux) | Обнаружение устройств, датчики и системные утилиты |
| [crates/oem](crates/oem) | Служба OEM и экранный индикатор |
| [driver](driver) | Модуль ядра INOU и конфигурация DKMS |
| [locales](locales) | Переводы на английский, русский и упрощённый китайский |
| [packaging](packaging) | Скрипты установки и файлы для сборки пакетов |

Приложение распространяется по [лицензии MIT](LICENSE). Для драйвера ядра INOU в `driver/` и `crates/oem/driver/` действует лицензия [GPL-2.0-only](https://spdx.org/licenses/GPL-2.0-only.html), указанная в исходных файлах.
