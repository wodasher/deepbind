#!/bin/sh
# Collects the files of a Linux release in dist/:
#   deepbind-linux-x86_64          the executable, used by automatic updates
#   deepbind-linux-x86_64.tar.gz   the download, with the installer
# Usage: packaging/linux/package.sh [path of the built executable]
set -eu

cd "$(dirname "$0")/../.."
exe="${1:-target/release/deepbind}"
name=deepbind-linux-x86_64
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT

mkdir -p dist "$stage/$name"
install -m 755 "$exe" "dist/$name"
install -m 755 "$exe" "$stage/$name/deepbind"
install -m 755 packaging/linux/install.sh "$stage/$name/install.sh"
install -m 644 packaging/linux/deepbind.desktop docs/deepbind-icon.png "$stage/$name/"
mv "$stage/$name/deepbind-icon.png" "$stage/$name/deepbind.png"
tar -C "$stage" --owner=0 --group=0 -czf "dist/$name.tar.gz" "$name"
ls -l dist
