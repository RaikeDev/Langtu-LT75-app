#!/bin/sh
# Installs the program from the unpacked archive. Run with sudo.
set -eu
cd "$(dirname "$0")"
install -Dm755 langtu-screen /usr/local/bin/langtu-screen
install -Dm644 71-langtu-lt75-access.rules /etc/udev/rules.d/71-langtu-lt75-access.rules
install -Dm644 local.langtu.Display.desktop /usr/local/share/applications/local.langtu.Display.desktop
udevadm control --reload
echo 'Done. Reconnect the keyboard cable. / Готово. Переподключи кабель клавиатуры.'
