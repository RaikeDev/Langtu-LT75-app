# LANGTU LT75 Pro for Linux and Windows

[Русский](README.md)

`langtu-screen` sets up the LT75 Pro keyboard: it puts pictures and animations on the small screen, syncs the clock, controls the lighting and remaps keys. This is an unofficial project. It works over the USB cable only.

It was made because the vendor's program froze for the author when changing the picture on the screen, and its interface turned out to be inconvenient.

![The langtu-screen window](docs/app-en.png)

## Why it is better than the vendor's program

- **The picture on the screen does change.** Writing to slot 1 is tested on the keyboard under Linux. It runs in the background, so the window is not blocked, and the keyboard confirms every block of data.
- **Linux and Windows.** The same program with the same window. The vendor's one is made for Windows only.
- **A simple window.** Four tabs. Drop a file into the window, crop, zoom and rotate it, and see at once how it will fit the screen.
- **More formats.** WebP opens in addition to PNG, JPEG and GIF.
- **It never writes on its own.** Settings reach the keyboard only by a button or a command. The vendor's program writes the time when it starts and the lighting when its tab is opened.
- **Russian language.** The vendor's program has only English and Chinese.
- **Command line.** The picture, clock and lighting colour can be changed from scripts.
- **Open code.** You can see what exactly is sent to the keyboard and build the program yourself.

What is still missing is listed in the [full comparison](#comparison-with-the-vendors-program).

## Installation

Ready-made files are in [Releases](https://github.com/RaikeDev/Langtu-LT75-app/releases).

| System | File | What to do |
| --- | --- | --- |
| Windows 10 and 11 | `langtu-screen-…-windows-x86_64.zip` | unpack the whole folder and run `langtu-screen.exe` |
| Debian 13, Ubuntu 25.04 and newer | `langtu-screen-…-linux-x86_64.deb` | `sudo apt install ./langtu-screen-…-linux-x86_64.deb` |
| Other Linux | `langtu-screen-…-linux-x86_64.tar.gz` | unpack and run `sudo ./install.sh` |

Linux needs GTK 4.16, libadwaita 1.7, glibc 2.41 or newer and a local graphical session with systemd-logind, which gives access to the keyboard. There is no access over SSH. After installing, reconnect the cable and check the access: `langtu-screen status`.

The Windows file is not signed, so SmartScreen may show a warning. Close the vendor's program before writing: on Windows `langtu-screen` cannot see that the keyboard is in use by it.

## Usage

Without arguments the program opens a window with four tabs:

- **Screen**: crop, rotation, animation speed and writing to a slot.
- **Lighting**: 19 effects with colour, brightness, speed and direction, a separate colour for each key, off.
- **Keys**: replace a key with another key or combination, a mouse button, music and volume control, or disable it. Writing replaces the whole main layer, Fn combinations stay the same.
- **Settings**: clock, program language, sleep time, key response delay, blocking of Win, Alt + Tab and Alt + F4.

The program cannot read settings from the keyboard, so it shows the last ones it wrote. They are stored in `~/.config/langtu-screen/keyboard.ini`, on Windows in `%LOCALAPPDATA%\langtu-screen\keyboard.ini`. Macros, the Fn layer and music lighting are not supported.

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

## Comparison with the vendor's program

Compared with LANGTU Driver Beta 1.0.0.7.

![The vendor's program window](docs/vendor.png)

| Feature | Vendor's | langtu-screen |
| --- | --- | --- |
| System | Windows | Linux, Windows |
| Language | English, Chinese | English, Russian |
| Connection | cable, 2.4 GHz (screen over the cable only) | cable |
| Picture in any of the three slots | yes | yes |
| Animation in slot 1 | yes | yes * |
| Crop, zoom and rotation | not found | yes |
| WebP | no | yes |
| Drawing, text, frame editing, GIF export | yes | no |
| Clock sync | yes | yes |
| 19 lighting effects, separate colour for each key | yes | yes * |
| Music lighting and effects streamed from the computer | yes | no |
| Key remapping, combinations, mouse, multimedia | yes | yes * |
| Fn layer and macros | yes | no |
| Sleep, key response delay, blocking of Win, Alt + Tab, Alt + F4 | yes | yes |
| Profiles, keyboard reset, firmware update | yes | no |
| Command line | not found | yes |
| Writes to the keyboard without a button press | yes: the time at start, the lighting when its tab is opened | no |

\* Implemented, but not yet tested on the keyboard itself. The Windows version has not been tested on real Windows with the keyboard yet.

## Building

You need Rust 1.89 or newer, GTK 4.16 and libadwaita 1.7 or newer with development files, and `pkg-config`. The ready files appear in the `dist` folder.

```bash
bash packaging/linux.sh
```

On Windows, build in an MSYS2 UCRT64 window:

```bash
pacman -S --needed mingw-w64-ucrt-x86_64-{gcc,rust,gtk4,libadwaita,librsvg,pkgconf}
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
