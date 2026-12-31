#!/usr/bin/bash
set -euo pipefail

fail() {
    echo "$1" >&2
    exit 1
}

# Prints the hidraw node of the given USB interface of the keyboard.
find_node() {
    local device node
    for device in /sys/bus/usb/devices/*; do
        [[ -r $device/product && $(< "$device/product") == LT75PR0-USB ]] || continue
        [[ $(< "$device/idVendor"):$(< "$device/idProduct") == 0c45:8009 ]] || continue
        for node in "$device/${device##*/}:1.$1"/*/hidraw/hidraw*; do
            [[ -c /dev/${node##*/} ]] || continue
            echo "/dev/${node##*/}"
            return
        done
    done
    return 1
}

if [[ $EUID != 0 || ! ${PKEXEC_UID:-} =~ ^[1-9][0-9]*$ ]]; then
    fail 'Запусти «LANGTU LT75 Pro (Wine)» из меню приложений.'
fi
[[ ${1:-} =~ ^wayland-[0-9]+$ ]] || fail 'Нужен сеанс Wayland.'

uid=$PKEXEC_UID
gid=$(id -g "$uid")
home=$(getent passwd "$uid" | cut -d: -f6)
work=$home/.local/share/langtu-wine
runtime=/run/user/$uid
socket=$runtime/$1
[[ -S $socket ]] || fail "Не найден сокет Wayland $socket."
[[ -r $work/app/DeviceDriver.exe ]] || fail "Не найдена фирменная программа: $work/app/DeviceDriver.exe."

display=$(find_node 2) && control=$(find_node 3) ||
    fail 'Подключи LT75 Pro кабелем и переключи её в режим USB.'
nodes=("$display" "$control")

# langtu-screen takes the same lock on the control interface.
exec 9<> "$control"
flock -n 9 || fail 'Клавиатура занята другой программой. Закрой её и повтори.'

saved=$(mktemp -d /run/langtu-wine-acl.XXXXXX)
for n in 0 1; do
    getfacl -p "${nodes[n]}" > "$saved/$n.acl"
    stat -c '%d:%i' "${nodes[n]}" > "$saved/$n.inode"
done
cleanup() {
    for n in 0 1; do
        if [[ $(stat -c '%d:%i' "${nodes[n]}" 2>/dev/null || true) == $(< "$saved/$n.inode") ]]; then
            setfacl -P --restore="$saved/$n.acl" || echo "Не удалось вернуть права на ${nodes[n]}." >&2
        fi
    done
    rm -f "$saved/0.acl" "$saved/1.acl" "$saved/0.inode" "$saved/1.inode"
    rmdir "$saved"
}
trap cleanup EXIT
trap 'exit 143' TERM INT
setfacl -m "u:$uid:rw" "${nodes[@]}"

# Bash runs traps during wait, but not while a foreground command is running.
/usr/bin/setpriv --reuid="$uid" --regid="$gid" --init-groups -- /usr/bin/bwrap --unshare-all --die-with-parent \
    --ro-bind /usr /usr --ro-bind /bin /bin --ro-bind /lib /lib --ro-bind-try /lib64 /lib64 \
    --dev /dev --proc /proc --tmpfs /tmp --ro-bind /sys /sys --ro-bind /run/udev /run/udev \
    --dev-bind "${nodes[0]}" "${nodes[0]}" --dev-bind "${nodes[1]}" "${nodes[1]}" \
    --dir /etc --ro-bind /etc/fonts /etc/fonts --dir "$runtime" --ro-bind "$socket" "$socket" \
    --bind "$work" /work --setenv HOME /work --setenv XDG_RUNTIME_DIR "$runtime" \
    --setenv WAYLAND_DISPLAY "$1" --unsetenv DISPLAY --unsetenv DBUS_SESSION_BUS_ADDRESS \
    --setenv WINEPREFIX /work/prefix --setenv WINEDLLOVERRIDES 'mscoree,mshtml=' \
    --chdir /work/app /usr/bin/wine DeviceDriver.exe 9>&- &
wait $!
