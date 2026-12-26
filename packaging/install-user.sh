#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
data="${XDG_DATA_HOME:-$HOME/.local/share}"
dir="$data/MechrevoCenterDistro"
id=io.github.Matvel007.MechrevoCenterDistro
cargo build --locked --release --target-dir target
mkdir -p "$dir" "$data/applications" "$data/icons/hicolor/scalable/apps"
install -m 755 target/release/mechrevo "$dir/mechrevo.new"
mv "$dir/mechrevo.new" "$dir/mechrevo"
mkdir -p "$HOME/.local/bin"
cli="$HOME/.local/bin/mechrevo"
if [ ! -e "$cli" ] && [ ! -L "$cli" ]; then
    ln -s "$dir/mechrevo" "$cli"
fi
install -m 644 assets/mechrevo.svg "$data/icons/hicolor/scalable/apps/$id.svg"
cat > "$data/applications/$id.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=MechrevoCenterDistro
Comment=MECHREVO Control Center
Comment[ru]=Центр управления MECHREVO
Comment[zh_CN]=MECHREVO 控制中心
Exec="$dir/mechrevo"
Icon=$id
StartupWMClass=$id
Terminal=false
Categories=Settings;HardwareSettings;
EOF
if command -v kbuildsycoca6 >/dev/null; then kbuildsycoca6; fi
