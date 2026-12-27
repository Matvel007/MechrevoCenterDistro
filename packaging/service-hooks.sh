#!/bin/sh
# Shared package lifecycle hooks. Dry-run is intended for package CI only.
set -eu

action=${1:-}
systemctl_cmd=${SYSTEMCTL:-systemctl}

if [ "${MECHREVO_SERVICE_HOOK_DRY_RUN:-0}" = 1 ]; then
    echo "dry-run: service hook $action"
    exit 0
fi

case "$action" in
    install)
        if ! "$systemctl_cmd" enable mechrevo-oem.service; then
            echo "mechrevo: could not enable OEM service" >&2
        fi
        if ! "$systemctl_cmd" enable mechrevo-turbo.service; then
            echo "mechrevo: could not enable turbo restore service" >&2
        fi
        if [ -d /run/systemd/system ]; then
            "$systemctl_cmd" daemon-reload || echo "mechrevo: daemon-reload failed" >&2
            "$systemctl_cmd" restart mechrevo-oem.service || echo "mechrevo: OEM startup failed" >&2
            "$systemctl_cmd" restart mechrevo-turbo.service || echo "mechrevo: turbo restore failed" >&2
            if ! "$systemctl_cmd" is-active --quiet mechrevo-oem.service; then
                echo "mechrevo: OEM inactive; check firmware support, DKMS and journalctl -u mechrevo-oem" >&2
            fi
        fi
        ;;
    remove)
        "$systemctl_cmd" stop mechrevo-oem.service 2>/dev/null || true
        "$systemctl_cmd" disable mechrevo-oem.service 2>/dev/null || true
        "$systemctl_cmd" stop mechrevo-turbo.service 2>/dev/null || true
        "$systemctl_cmd" disable mechrevo-turbo.service 2>/dev/null || true
        "$systemctl_cmd" daemon-reload 2>/dev/null || true
        ;;
    *)
        echo "usage: $0 {install|remove}" >&2
        exit 2
        ;;
esac
