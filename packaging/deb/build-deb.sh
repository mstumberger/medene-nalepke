#!/usr/bin/env bash
# Build a .deb from an already built Linux x86_64 binary. Nothing is compiled here.
# Usage: packaging/deb/build-deb.sh <path-to-binary> [output-dir]
set -euo pipefail
export LC_ALL=C
umask 022

if [[ $# -lt 1 || $# -gt 2 ]]; then
    echo "usage: $0 <path-to-binary> [output-dir]" >&2
    exit 2
fi

here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
repo=$(cd -- "$here/../.." && pwd)
binary=$1
out_dir=${2:-$repo/dist}
name=medene-nalepke

[[ -f $binary ]] || { echo "not a file: $binary" >&2; exit 1; }
# ELF magic, then e_machine 0x3e (x86-64)
[[ $(head -c 4 -- "$binary" | tail -c 3) == ELF && $(od -An -tx1 -j18 -N2 -- "$binary" | tr -d ' \n') == 3e00 ]] ||
    { echo "not an x86-64 ELF binary: $binary" >&2; exit 1; }

version=$(sed -n '/^\[package\]/,/^\[lib\]/s/^version *= *"\([^"]*\)".*/\1/p' "$repo/Cargo.toml")
[[ $version =~ ^[0-9][0-9A-Za-z.+~-]*$ ]] || { echo "no version in Cargo.toml" >&2; exit 1; }

# Oldest glibc the binary can run with: the highest GLIBC_x.y symbol version it names.
glibc=$(grep -ao 'GLIBC_[0-9][0-9.]*' -- "$binary" | sed 's/^GLIBC_//; s/\.$//' | sort -uV | tail -n 1)
[[ -n $glibc ]] || { echo "no GLIBC version found in the binary" >&2; exit 1; }

stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
chmod 0755 "$stage"

install -D -m 0755 -- "$binary" "$stage/usr/bin/$name"
for png in "$repo"/assets/ikone/icon-*.png; do
    size=${png##*/icon-}
    size=${size%.png}
    install -D -m 0644 -- "$png" "$stage/usr/share/icons/hicolor/${size}x${size}/apps/$name.png"
done
install -D -m 0644 -- "$repo/assets/icon.svg" "$stage/usr/share/icons/hicolor/scalable/apps/$name.svg"

# Not in /usr/share/applications: the menu item is optional, postinst copies it there.
# Comment lines describe the manual installation and are left out.
mkdir -p "$stage/usr/share/$name" "$stage/usr/share/doc/$name" "$stage/DEBIAN"
grep -v '^#' "$repo/assets/$name.desktop" > "$stage/usr/share/$name/$name.desktop"

cat > "$stage/usr/share/doc/$name/copyright" <<'COPYRIGHT'
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: medene-nalepke
Source: https://github.com/mstumberger/medene-nalepke

Files: *
Copyright: 2026 the medene-nalepke authors
License: GPL-3.0-or-later
 This program is free software: you can redistribute it and/or modify it under
 the terms of the GNU General Public License as published by the Free Software
 Foundation, either version 3 of the License, or (at your option) any later
 version.
 .
 This program is distributed in the hope that it will be useful, but WITHOUT ANY
 WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR
 A PARTICULAR PURPOSE. See the GNU General Public License for more details.
 .
 On Debian systems the full text of the GNU General Public License version 3 is
 in /usr/share/common-licenses/GPL-3.
COPYRIGHT

for script in config postinst postrm; do
    install -m 0755 -- "$here/$script" "$stage/DEBIAN/$script"
done
install -m 0644 -- "$here/templates" "$stage/DEBIAN/templates"

installed_size=$(du -k -s --exclude=DEBIAN "$stage" | cut -f1)
cat > "$stage/DEBIAN/control" <<CONTROL
Package: $name
Version: $version
Architecture: amd64
Maintainer: mstumberger <mstumberger@users.noreply.github.com>
Installed-Size: $installed_size
Depends: libc6 (>= $glibc), libgcc-s1, debconf (>= 0.5) | debconf-2.0
Recommends: cups-client
Section: graphics
Priority: optional
Homepage: https://github.com/mstumberger/medene-nalepke
Description: design and print labels for honey jars
 Medene nalepke designs and prints labels for honey jars on label sheets.
 The user interface is in Slovenian.
CONTROL

(cd "$stage" && find usr -type f -print0 | sort -z | xargs -0 md5sum > DEBIAN/md5sums)

mkdir -p -- "$out_dir"
deb="$out_dir/${name}_${version}_amd64.deb"
dpkg-deb --build --root-owner-group "$stage" "$deb"
echo "built: $deb"
