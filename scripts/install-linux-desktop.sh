#!/usr/bin/env bash
# Installs the Sharpener desktop entry and app icon into the user's home, so the launcher and the
# task manager show the app with its icon. The window's app id is "sharpener", which is what ties
# it to the entry, so the icon shows for any build of the app. The entry and icons named
# sketch-rs, from before the rename, are removed.
#
# Usage: scripts/install-linux-desktop.sh [path-to-sharpener]
#
# Without an argument the script takes the binary next to the scripts folder, as in the Linux
# download, then from the PATH, then from the cargo target directory.
set -euo pipefail

cd "$(dirname "$0")/.."

bin=${1:-}
if [ -z "$bin" ]; then
    for candidate in sharpener "$(command -v sharpener || true)" target/release/sharpener target/debug/sharpener; do
        if [ -n "$candidate" ] && [ -x "$candidate" ]; then
            bin=$candidate
            break
        fi
    done
fi

if [ -z "$bin" ]; then
    echo "no sharpener binary found, pass its path as the first argument" >&2
    exit 1
fi
if [ ! -f "$bin" ]; then
    echo "$bin is not a file" >&2
    exit 1
fi
bin=$(readlink -f "$bin")

data=${XDG_DATA_HOME:-$HOME/.local/share}
apps=$data/applications
icons=$data/icons/hicolor

# Escape the executable for Exec quoting, then for desktop-entry string parsing.
exec_path=${bin//\\/\\\\}
exec_path=${exec_path//\"/\\\"}
exec_path=${exec_path//\$/\\\$}
exec_path=${exec_path//`/\\`}
exec_path=${exec_path//%/%%}
exec_path=${exec_path//\\/\\\\}
exec_path=${exec_path//$'\n'/\\n}
exec_path=${exec_path//$'\r'/\\r}
exec_path=${exec_path//$'\t'/\\t}

mkdir -p "$apps"
while IFS= read -r line; do
    case "$line" in
        Exec=*) printf 'Exec="%s" %%f\n' "$exec_path" ;;
        *) printf '%s\n' "$line" ;;
    esac
done < packaging/linux/sharpener.desktop > "$apps/sharpener.desktop"
rm -f "$apps/sketch-rs.desktop"

for dir in packaging/linux/icons/hicolor/*/apps; do
    size=$(basename "$(dirname "$dir")")
    mkdir -p "$icons/$size/apps"
    install -m644 "$dir"/* "$icons/$size/apps/"
    rm -f "$icons/$size/apps/sketch-rs.png" "$icons/$size/apps/sketch-rs.svg"
done

# Refresh the caches the desktop shell reads.
if command -v update-desktop-database >/dev/null; then
    update-desktop-database "$apps"
fi
if command -v gtk-update-icon-cache >/dev/null; then
    gtk-update-icon-cache -f -t "$data/icons" || true
fi
if command -v kbuildsycoca6 >/dev/null; then
    kbuildsycoca6 --noincremental
fi

echo "installed $apps/sharpener.desktop"
echo "installed the icons under $icons"
echo "the launcher entry runs $bin"
