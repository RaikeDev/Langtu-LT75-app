# LANGTU LT75 Pro для Linux и Windows

[English](README.en.md)

`langtu-screen` настраивает клавиатуру LT75 Pro: загружает картинки и анимации на экранчик, синхронизирует часы, управляет подсветкой, переназначает клавиши. Проект неофициальный. Работает только по кабелю USB.

Программа появилась потому, что у автора фирменная зависала при попытке сменить картинку на экранчике, а её интерфейс оказался неудобным.

## Сравнение с фирменной программой

| Фирменная программа | langtu-screen |
| --- | --- |
| ![Экранчик, Фирменная программа](docs/vendor-screen.png) | ![Экранчик, langtu-screen](docs/app-screen-ru.png) |
| ![Подсветка, Фирменная программа](docs/vendor-lighting.png) | ![Подсветка, langtu-screen](docs/app-lighting-ru.png) |
| ![Клавиши, Фирменная программа](docs/vendor-keys.png) | ![Клавиши, langtu-screen](docs/app-keys-ru.png) |
| ![Настройки, Фирменная программа](docs/vendor-settings.png) | ![Настройки, langtu-screen](docs/app-settings-ru.png) |

## Установка

Готовые файлы лежат в разделе [Releases](https://github.com/RaikeDev/Langtu-LT75-app/releases).

| Система | Файл | Что сделать |
| --- | --- | --- |
| Windows 10 и 11 | `langtu-screen-…-windows-x86_64.zip` | распаковать всю папку и запустить `langtu-screen.exe` |
| Debian 13, Ubuntu 25.04 и новее | `langtu-screen-…-linux-x86_64.deb` | `sudo apt install ./langtu-screen-…-linux-x86_64.deb` |
| Другой Linux | `langtu-screen-…-linux-x86_64.tar.gz` | распаковать и выполнить `sudo ./install.sh` |

На Linux нужны GTK 4.16, libadwaita 1.7, glibc 2.41 или новее и локальный графический сеанс с systemd-logind: он выдаёт доступ к клавиатуре. По SSH доступа не будет. После установки переподключи кабель и проверь доступ: `langtu-screen status`.

Файл для Windows не подписан, поэтому SmartScreen может показать предупреждение. Перед записью закрой фирменную программу: на Windows `langtu-screen` не видит, что клавиатура занята ею.

## Использование

Без аргументов открывается окно с четырьмя вкладками:

- **Экранчик**: кадрирование, поворот, скорость анимации и запись в слот.
- **Подсветка**: 19 эффектов с цветом, яркостью, скоростью и направлением, свой цвет для каждой клавиши, выключение.
- **Клавиши**: замена клавиши на другую клавишу или сочетание, кнопку мыши, управление музыкой и громкостью либо её отключение. Запись заменяет весь основной слой, сочетания с Fn не меняются.
- **Настройки**: часы, язык программы, время до сна, задержка нажатия, блокировка Win, Alt + Tab и Alt + F4.

Прочитать настройки из клавиатуры программа не умеет, поэтому показывает последние записанные ею. Они хранятся в `~/.config/langtu-screen/keyboard.ini`, на Windows в `%LOCALAPPDATA%\langtu-screen\keyboard.ini`. Макросы, слой Fn и подсветка под музыку не поддерживаются.

Запись картинок и анимаций, часы, подсветка, замена клавиш и настройки проверены на самой клавиатуре под Linux. Работа на Windows пока не проверена.

Язык окна и команд, русский или английский, берётся из системы. Другой можно выбрать на вкладке "Настройки", он включится после перезапуска программы.

Остальные команды:

| Команда | Действие |
| --- | --- |
| `langtu-screen preview ФАЙЛ` | открыть файл в редакторе |
| `langtu-screen upload ФАЙЛ` | записать файл без редактора |
| `langtu-screen check-file ФАЙЛ` | проверить файл без записи |
| `langtu-screen clock` | синхронизировать часы |
| `langtu-screen light RRGGBB 1-5` | задать цвет и яркость подсветки |
| `langtu-screen status` | проверить подключение и доступ |

Поддерживаются PNG, JPEG, WebP и GIF размером до 32 МБ. Анимация (GIF или WebP, до 108 кадров) записывается в слот 1, картинка в любой из трёх слотов на выбор, командой `upload` в слот 2. Прежнее содержимое слота заменяется, прочитать его из клавиатуры нельзя. Кадр показывается не дольше 510 мс.

## Сборка

Нужны Rust 1.89 или новее, GTK 4.16 и libadwaita 1.7 или новее с файлами для разработки, `pkg-config`. Готовые файлы появляются в папке `dist`.

```bash
bash packaging/linux.sh
```

На Windows сборка идёт в окне MSYS2 UCRT64:

```bash
pacman -S --needed mingw-w64-ucrt-x86_64-{gcc,rust,gtk4,libadwaita,librsvg,pkgconf}
bash packaging/windows.sh
```

На GitHub эти же файлы собираются автоматически. Метка вида `v0.4.0` создаёт черновик выпуска.

## Клавиши F1-F12 на Linux

Клавиатура представляется устройством Apple, поэтому по умолчанию верхний ряд может работать как мультимедийный. Скрипт переключает его на F1-F12 и пересобирает загрузочный образ. Прежние значения сохраняются в `/var/backups/langtu-lt75`.

```bash
sudo python3 apply-system-settings.py
```

## Фирменная программа через Wine

Необязательная часть. Нужны Wine, bubblewrap, acl, polkit с графическим агентом и сеанс Wayland. Файлы фирменной программы должны лежать в `~/.local/share/langtu-wine/app`, главный файл называется `DeviceDriver.exe`.

```bash
sudo install -Dm644 run-vendor-in-wine.sh /usr/local/libexec/langtu-lt75-wine.sh
install -Dm644 langtu-vendor-wine.service ~/.config/systemd/user/langtu-vendor-wine.service
install -Dm644 local.langtu.Vendor.desktop ~/.local/share/applications/local.langtu.Vendor.desktop
systemctl --user daemon-reload
```
