#!/bin/sh
# Installs Deepbind for the current user and lets it use the keyboard and
# mouse. Run it from the extracted folder:   ./install.sh
# Remove everything again with:              ./install.sh --uninstall
set -eu

cd "$(dirname "$0")"
bin="$HOME/.local/bin"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
icons="$data/icons/hicolor/192x192/apps"

if [ "$(id -u)" = 0 ]; then
    echo "Run this as your normal user; it asks for the password when needed." >&2
    exit 1
fi

if [ "${1:-}" = "--uninstall" ]; then
    rm -f "$bin/deepbind" "$data/applications/deepbind.desktop" "$icons/deepbind.png"
    sudo rm -f /etc/udev/rules.d/70-deepbind.rules /etc/modules-load.d/deepbind.conf
    sudo udevadm control --reload
    echo "Removed. Profiles are kept in ${XDG_CONFIG_HOME:-$HOME/.config}/deepbind."
    echo "Restart the computer to end the access to the keyboard and mouse."
    exit 0
fi

mkdir -p "$bin" "$data/applications" "$icons"
# In two steps, because a running program cannot be overwritten.
cp deepbind "$bin/deepbind.new"
chmod 755 "$bin/deepbind.new"
mv -f "$bin/deepbind.new" "$bin/deepbind"
cp deepbind.png "$icons/deepbind.png"
# Full path: ~/.local/bin is not on every desktop's PATH.
sed "s|^Exec=.*|Exec=\"$bin/deepbind\"|" deepbind.desktop > "$data/applications/deepbind.desktop"

echo "Deepbind needs permission to read the keyboard and mouse and to send input."
sudo "$bin/deepbind" --setup-input

echo "Installed. Start Deepbind from the applications menu or with: $bin/deepbind"
