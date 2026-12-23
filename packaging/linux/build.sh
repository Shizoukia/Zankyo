#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
case "${1:-}" in
    deb|arch) ;;
    *) printf 'Usage: sh packaging/linux/build.sh deb|arch [linux-x86_64-binary]\n' >&2; exit 2 ;;
esac

version=$(awk -F'"' '/^version = / {print $2;exit}' Cargo.toml)
binary=${2:-target/release/zankyo}
if [ "$#" -lt 2 ]; then
    cargo build --release --locked --bin zankyo
fi
LC_ALL=C readelf -h "$binary" | grep -q 'X86-64' || { printf 'Expected an x86_64 Linux binary\n' >&2; exit 1; }
out="$PWD/target/linux"
mkdir -p "$out"
stage=$(mktemp -d "$out/stage.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
root="$stage/root"
sh packaging/linux/install.sh "$binary" "$root"
if [ "$1" = deb ]; then
    install -d "$root/DEBIAN"
    version=$(printf '%s' "$version" | tr '-' '~')
    sed "s/@VERSION@/$version/" packaging/linux/control > "$root/DEBIAN/control"
    dpkg-deb -Zxz --root-owner-group --build "$root" "$out/zankyo_${version}-1_amd64.deb"
else
    version=$(printf '%s' "$version" | tr -d '-')
    sed "s/^pkgver=.*/pkgver=$version/" packaging/linux/PKGBUILD > "$stage/PKGBUILD"
    (cd "$stage" && PKGDEST="$out" PKGEXT=.pkg.tar.zst makepkg --force --nodeps)
fi
