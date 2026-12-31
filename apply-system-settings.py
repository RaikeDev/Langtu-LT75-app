#!/usr/bin/python3
"""Make F1-F12 the default keys on the LT75 and keep the setting after a reboot."""

import os
import shutil
import subprocess
from datetime import datetime
from pathlib import Path

PARAMETER = Path('/sys/module/hid_apple/parameters/fnmode')
SOURCE = Path(__file__).resolve().with_name('70-langtu-lt75.conf')
CONFIG = Path('/etc/modprobe.d') / SOURCE.name
BACKUPS = Path('/var/backups/langtu-lt75')
BUILDERS = (
    ['/usr/bin/limine-mkinitcpio'],
    ['/usr/bin/mkinitcpio', '-P'],
    ['/usr/bin/dracut', '--regenerate-all', '--force'],
    ['/usr/sbin/update-initramfs', '-u', '-k', 'all'],
)


def main():
    if os.geteuid() != 0:
        raise SystemExit('Run this script as root.')
    if not PARAMETER.is_file():
        raise SystemExit('The hid_apple driver is not loaded; no changes applied.')
    content = SOURCE.read_text()

    backup = BACKUPS / datetime.now().strftime('%Y%m%d-%H%M%S')
    backup.mkdir(parents=True, mode=0o700)
    (backup / 'previous-fnmode.txt').write_text(PARAMETER.read_text())
    if CONFIG.exists():
        shutil.copy2(CONFIG, backup)

    # The live setting goes first: if the driver rejects it, nothing else has changed.
    PARAMETER.write_text('2\n')
    if PARAMETER.read_text().strip() != '2':
        raise SystemExit('The driver did not accept the new mode; no files changed.')
    temporary = CONFIG.with_suffix('.tmp')
    temporary.write_text(content)
    temporary.chmod(0o644)
    temporary.replace(CONFIG)
    print('F1-F12 are now the default keys.', flush=True)

    builder = next((command for command in BUILDERS if Path(command[0]).is_file()), None)
    if builder is None:
        print('No supported initramfs generator found. '
              'If hid_apple is in your boot image, rebuild it manually.')
        return
    print('Rebuilding the boot images. This can take several minutes, do not interrupt it.', flush=True)
    log = backup / 'boot-image-update.log'
    with log.open('w') as output:
        result = subprocess.run(builder, stdout=output, stderr=subprocess.STDOUT)
    if result.returncode:
        raise SystemExit(f'The boot image update failed with code {result.returncode}. Log: {log}')
    print('Boot images rebuilt.')


if __name__ == '__main__':
    main()
