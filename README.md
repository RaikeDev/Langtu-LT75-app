# LANGTU LT75 Pro для Linux

Программа `langtu-screen` загружает картинки и анимации на экранчик клавиатуры, синхронизирует часы, управляет подсветкой, переназначает клавиши и меняет настройки клавиатуры. Работает только по кабелю USB.

## Что нужно

- Для сборки: Rust 1.88 или новее, GTK 4.16 и libadwaita 1.7 или новее с файлами для разработки, `pkg-config`.
- Для работы: GTK 4.16, libadwaita 1.7 или новее и ImageMagick 7 (`/usr/bin/magick`).
- Локальный графический сеанс с systemd-logind: он выдаёт доступ к клавиатуре. По SSH доступа не будет.

## Установка

Команды выполняются из папки проекта.

```bash
cargo build --release --locked --manifest-path rust/Cargo.toml
sudo install -Dm755 rust/target/release/langtu-screen /usr/local/bin/langtu-screen
sudo install -Dm644 rust/71-langtu-lt75-access.rules /etc/udev/rules.d/71-langtu-lt75-access.rules
install -Dm644 rust/local.langtu.Display.desktop ~/.local/share/applications/local.langtu.Display.desktop
sudo udevadm control --reload
```

После этого переподключи кабель и проверь доступ: `langtu-screen status`.

## Использование

Без аргументов открывается окно с четырьмя вкладками:

- **Экранчик**: кадрирование, поворот, скорость анимации и запись в слот.
- **Подсветка**: 19 эффектов с цветом, яркостью, скоростью и направлением, свой цвет для каждой клавиши, выключение.
- **Клавиши**: замена клавиши на другую клавишу или сочетание, кнопку мыши, управление музыкой и громкостью либо её отключение. Запись заменяет весь основной слой, сочетания с Fn не меняются.
- **Настройки**: часы, время до сна, задержка нажатия, блокировка Win, Alt + Tab и Alt + F4.

Прочитать настройки из клавиатуры программа не умеет, поэтому показывает последние записанные ею. Они хранятся в `~/.config/langtu-screen/keyboard.ini`. Макросы, слой Fn и подсветка под музыку не поддерживаются.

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

## Клавиши F1-F12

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
