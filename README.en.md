# LANGTU LT75 Pro for Linux and Windows

[Русский](README.md)

`langtu-screen` sets up the LT75 Pro keyboard: it puts pictures and animations on the small screen, syncs the clock, controls the lighting, remaps keys and records macros. This is an unofficial project. It works over the USB cable and the 2.4 GHz receiver, not over Bluetooth.

It was made because the vendor's program froze for the author when changing the picture on the screen, and its interface turned out to be inconvenient.

## Comparison with the vendor's program

| Vendor's program | langtu-screen |
| --- | --- |
| ![Screen, Vendor's program](docs/vendor-screen.png) | ![Screen, langtu-screen](docs/app-screen-en.png) |
| ![Lighting, Vendor's program](docs/vendor-lighting.png) | ![Lighting, langtu-screen](docs/app-lighting-en.png) |
| ![Keys, Vendor's program](docs/vendor-keys.png) | ![Keys, langtu-screen](docs/app-keys-en.png) |
| ![Settings, Vendor's program](docs/vendor-settings.png) | ![Settings, langtu-screen](docs/app-settings-en.png) |

## Installation

Ready-made files are in [Releases](https://github.com/RaikeDev/Langtu-LT75-app/releases).

| System | File | What to do |
| --- | --- | --- |
| Windows 10 and 11 | `langtu-screen-…-windows-x86_64-setup.exe` | run it, the program appears in the Start menu |
| Windows without installing | `langtu-screen-…-windows-x86_64.zip` | unpack the whole folder and run `langtu-screen.exe` |
| Debian 13, Ubuntu 25.04 and newer | `langtu-screen-…-linux-x86_64.deb` | `sudo apt install ./langtu-screen-…-linux-x86_64.deb` |
| Fedora 42 and newer | `langtu-screen-…-linux-x86_64.rpm` | `sudo dnf install ./langtu-screen-…-linux-x86_64.rpm` |
| Other Linux | `langtu-screen-…-linux-x86_64.tar.gz` | unpack and run `sudo ./install.sh` |

Linux needs GTK 4.16, libadwaita 1.7, glibc 2.41 or newer and a local graphical session with systemd-logind, which gives access to the keyboard. There is no access over SSH. After installing, reconnect the cable or the receiver and check the access: `langtu-screen status`.

The Windows files are not signed, so SmartScreen may show a warning. Close the vendor's program before writing: on Windows `langtu-screen` cannot see that the keyboard is in use by it.

## Usage

Without arguments the program opens a window with five tabs:

- **Screen**: crop, rotation, text over the picture, animation speed, writing to a slot and saving as GIF.
- **Lighting**: 19 effects with colour, brightness, speed and direction, a separate colour for each key, lighting that follows the music, off.
- **Keys**: replace a key with another key or combination, a mouse button, music and volume control, a macro, or disable it. The main layer and the layer with the Fn key are written separately, each as a whole.
- **Macros**: recorded presses with pauses, keys and mouse buttons.
- **Settings**: profiles, restoring the default settings, clock, program language, sleep time, key response delay, blocking of Win, Alt + Tab and Alt + F4.

The program cannot read settings from the keyboard, so it shows the last ones it wrote. They are stored in `~/.config/langtu-screen/keyboard.ini`, on Windows in `%LOCALAPPDATA%\langtu-screen\keyboard.ini`.

Writing to the screen, a separate colour for each key and music lighting work only over the cable. The keyboard reports its charge only over 2.4 GHz. On Linux music lighting needs the program `parec` from the PulseAudio tools.

Writing pictures and animations, the clock, lighting, keys, macros and settings are tested on the keyboard itself under Linux over the cable. Writing over 2.4 GHz, music lighting and Windows are not tested yet.

The language of the window and commands, English or Russian, follows the system. You can choose another one on the Settings tab, it applies after the program is restarted.

Other commands:

| Command | Action |
| --- | --- |
| `langtu-screen preview FILE` | open a file in the editor |
| `langtu-screen upload FILE` | write a file without the editor |
| `langtu-screen check-file FILE` | check a file without writing |
| `langtu-screen clock` | sync the clock |
| `langtu-screen light RRGGBB 1-5` | set the lighting colour and brightness |
| `langtu-screen status` | check the connection and access |

PNG, JPEG, WebP and GIF up to 32 MB are supported. An animation (GIF or WebP, up to 108 frames) goes to slot 1, a picture to any of the three slots, with the `upload` command to slot 2. The previous content of the slot is replaced and cannot be read back from the keyboard. A frame is shown for 510 ms at most.

## Building

You need Rust 1.89 or newer, GTK 4.16 and libadwaita 1.7 or newer with development files, and `pkg-config`. The ready files appear in the `dist` folder.

```bash
bash packaging/linux.sh
```

On Windows, build in an MSYS2 UCRT64 window:

```bash
pacman -S --needed mingw-w64-ucrt-x86_64-{gcc,rust,gtk4,libadwaita,librsvg,nsis,pkgconf}
bash packaging/windows.sh
```

GitHub builds the same files automatically. A tag such as `v0.4.0` creates a draft release.

## F1-F12 keys on Linux

The keyboard presents itself as an Apple device, so the top row may work as multimedia keys by default. The script switches it to F1-F12 and rebuilds the boot image. The previous values are saved in `/var/backups/langtu-lt75`.

```bash
sudo python3 apply-system-settings.py
```

## The vendor's program through Wine

This part is optional. You need Wine, bubblewrap, acl, polkit with a graphical agent and a Wayland session. The vendor's files must be in `~/.local/share/langtu-wine/app`, the main file is called `DeviceDriver.exe`.

```bash
sudo install -Dm644 run-vendor-in-wine.sh /usr/local/libexec/langtu-lt75-wine.sh
install -Dm644 langtu-vendor-wine.service ~/.config/systemd/user/langtu-vendor-wine.service
install -Dm644 local.langtu.Vendor.desktop ~/.local/share/applications/local.langtu.Vendor.desktop
systemctl --user daemon-reload
```
