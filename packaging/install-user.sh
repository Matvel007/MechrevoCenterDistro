#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
data="${XDG_DATA_HOME:-$HOME/.local/share}"
dir="$data/MechrevoCenterDistro"
id=io.github.Matvel007.MechrevoCenterDistro
cargo build --locked --release --target-dir target
mkdir -p "$dir" "$data/applications" "$data/icons/hicolor/scalable/apps"
# Optional local Control Center assets, never bundled in distribution packages.
if [ -n "${MECHREVO_FAN_TABLES:-}" ]; then
    mkdir -p "$dir/UserFanTables"
    for mode in Office Gaming Turbo; do
        file="DefaultFanTable_$mode.json"
        install -m 644 "$MECHREVO_FAN_TABLES/$file" "$dir/UserFanTables/$file"
    done
fi
install -m 755 target/release/mechrevo "$dir/mechrevo.new"
mv "$dir/mechrevo.new" "$dir/mechrevo"
install -m 755 target/release/mechrevo-oem-osd "$dir/mechrevo-oem-osd.new"
mv "$dir/mechrevo-oem-osd.new" "$dir/mechrevo-oem-osd"
mkdir -p "$HOME/.local/bin"
cli="$HOME/.local/bin/mechrevo"
if [ ! -e "$cli" ] && [ ! -L "$cli" ]; then
    ln -s "$dir/mechrevo" "$cli"
fi
install -m 644 assets/mechrevo.svg "$data/icons/hicolor/scalable/apps/$id.svg"
for mode in power-saver balanced performance; do
    install -m 644 "assets/mechrevo-mode-$mode.svg" "$data/icons/hicolor/scalable/apps/mechrevo-mode-$mode.svg"
done
config="${XDG_CONFIG_HOME:-$HOME/.config}"
if command -v systemctl >/dev/null 2>&1 &&
    systemctl --user is-active --quiet graphical-session.target; then
    mkdir -p "$config/systemd/user"
    cat > "$config/systemd/user/mechrevo-oem-osd.service" <<EOF
[Unit]
Description=Mechrevo OEM OSD
PartOf=graphical-session.target
After=graphical-session-pre.target

[Service]
ExecStart="$dir/mechrevo-oem-osd"
Restart=on-failure
RestartSec=3

[Install]
WantedBy=graphical-session.target
EOF
    systemctl --user daemon-reload
    systemctl --user enable mechrevo-oem-osd.service
    systemctl --user restart mechrevo-oem-osd.service
else
mkdir -p "$config/autostart"
cat > "$config/autostart/mechrevo-oem-osd.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Mechrevo OEM OSD
Exec="$dir/mechrevo-oem-osd"
Icon=$id
NoDisplay=true
X-GNOME-Autostart-enabled=true
EOF
fi
cat > "$data/applications/$id.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=MechrevoCenterDistro
Comment=MECHREVO Control Center
Comment[de]=MECHREVO Systemsteuerung
Comment[es]=Centro de control de MECHREVO
Comment[fr]=Centre de contrôle MECHREVO
Comment[ru]=Центр управления MECHREVO
Comment[zh_CN]=MECHREVO 控制中心
Exec="$dir/mechrevo"
Icon=$id
StartupWMClass=$id
Terminal=false
Categories=Settings;HardwareSettings;
EOF
if command -v update-desktop-database >/dev/null; then
    update-desktop-database "$data/applications" || true
fi
if command -v kbuildsycoca6 >/dev/null; then
    kbuildsycoca6 || true
elif command -v kbuildsycoca5 >/dev/null; then
    kbuildsycoca5 || true
fi
