#!/usr/bin/bash
# Builds dist/*.tar.gz and, where dpkg-deb and rpmbuild are available, dist/*.deb and dist/*.rpm.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release --locked --manifest-path rust/Cargo.toml
version=$(sed -n 's/^version = "\(.*\)"/\1/p' rust/Cargo.toml)
name=langtu-screen-$version-linux-x86_64
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p dist

mkdir "$work/$name"
install -m755 rust/target/release/langtu-screen packaging/install.sh "$work/$name"
install -m644 rust/71-langtu-lt75-access.rules rust/local.langtu.Display.desktop README.md README.en.md "$work/$name"
tar -C "$work" --owner=0 --group=0 -czf "dist/$name.tar.gz" "$name"

root=$work/root
install -Dm755 rust/target/release/langtu-screen "$root/usr/bin/langtu-screen"
install -Dm644 rust/71-langtu-lt75-access.rules "$root/usr/lib/udev/rules.d/71-langtu-lt75-access.rules"
install -Dm644 rust/local.langtu.Display.desktop "$root/usr/share/applications/local.langtu.Display.desktop"

if command -v rpmbuild > /dev/null; then
    # rpmbuild finds the needed libraries itself.
    cat > "$work/package.spec" <<END
Name: langtu-screen
Version: $version
Release: 1
Summary: Screen, lighting and key settings for the LANGTU LT75 Pro keyboard
License: Unspecified
%description
%{summary}.
%install
cp -a "$root/." "%{buildroot}"
%post
udevadm control --reload || :
%files
/usr/bin/langtu-screen
/usr/lib/udev/rules.d/71-langtu-lt75-access.rules
/usr/share/applications/local.langtu.Display.desktop
END
    rpmbuild -bb --quiet --define "_topdir $work/rpm" --define "_rpmfilename $name.rpm" \
        --define "_build_id_links none" --target x86_64 "$work/package.spec"
    cp "$work/rpm/RPMS/$name.rpm" dist
fi

command -v dpkg-deb > /dev/null || exit 0
mkdir "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<END
Package: langtu-screen
Version: $version
Architecture: amd64
Maintainer: LANGTU LT75 Pro app <noreply@github.com>
Depends: libc6 (>= 2.41), libgtk-4-1 (>= 4.16), libadwaita-1-0 (>= 1.7)
Section: utils
Priority: optional
Description: Screen, lighting and key settings for the LANGTU LT75 Pro keyboard
END
printf '#!/bin/sh\nudevadm control --reload || true\n' > "$root/DEBIAN/postinst"
chmod 755 "$root/DEBIAN/postinst"
dpkg-deb --root-owner-group --build "$root" "dist/$name.deb"
