#!/usr/bin/bash
# Builds dist/*-windows-x86_64.zip and dist/*-windows-x86_64-setup.exe. Run in the MSYS2 UCRT64 shell.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release --locked --manifest-path rust/Cargo.toml
version=$(sed -n 's/^version = "\(.*\)"/\1/p' rust/Cargo.toml)
name=langtu-screen-$version-windows-x86_64
out=dist/$name
rm -rf "$out"
mkdir -p "$out/lib" "$out/share/glib-2.0"

cp rust/target/release/langtu-screen.exe "$out"
# GTK looks for lib and share next to its DLLs.
cp -r "$MINGW_PREFIX/lib/gdk-pixbuf-2.0" "$out/lib"
cp -r "$MINGW_PREFIX/share/glib-2.0/schemas" "$out/share/glib-2.0"
mkdir "$out/share/icons"
cp -r "$MINGW_PREFIX/share/icons/Adwaita" "$MINGW_PREFIX/share/icons/hicolor" "$out/share/icons"
cp -r "$MINGW_PREFIX/share/licenses" "$out/share"
# GLib starts this helper to hand a second launch over to the open window.
cp "$MINGW_PREFIX/bin/gdbus.exe" "$out"
find "$out" -name '*.exe' -o -name '*.dll' | xargs ldd |
    awk -v prefix="$MINGW_PREFIX/bin/" 'index($3, prefix) == 1 { print $3 }' | sort -u |
    xargs cp -t "$out"
sed 's/$/\r/' README.md > "$out/README.txt"
sed 's/$/\r/' README.en.md > "$out/README.en.txt"

# Without the MSYS2 folders in PATH a missing DLL shows up here.
export PATH=/usr/bin:/c/Windows/System32
status=$("$out/langtu-screen.exe" status 2>&1 || true)
[[ $status == *LT75* ]] || { echo "The program does not start: $status"; exit 1; }
code=0
timeout 10 "$out/langtu-screen.exe" || code=$?
[[ $code == 124 ]] || { echo "The window closed with code $code"; exit 1; }

cd dist
rm -f "$name.zip"
/c/Windows/System32/tar.exe -a -cf "$name.zip" "$name"
"$MINGW_PREFIX/bin/makensis" -V2 -INPUTCHARSET UTF8 -DVERSION="$version" \
    -DSOURCE="$(cygpath -w "$PWD/$name")" -DTARGET="$(cygpath -w "$PWD/$name-setup.exe")" \
    "$(cygpath -w "$PWD/../packaging/windows.nsi")"
