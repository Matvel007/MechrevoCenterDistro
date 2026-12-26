#!/bin/sh
# Shared package lifecycle hooks. Dry-run is intended for package CI only.
set -eu

action=${1:-}
systemctl_cmd=${SYSTEMCTL:-systemctl}
module_path=${MECHREVO_MODULE_PATH:-/sys/module/mechrevo_inou}

if [ "${MECHREVO_SERVICE_HOOK_DRY_RUN:-0}" = 1 ]; then
    echo "dry-run: service hook $action"
    exit 0
fi

case "$action" in
    install)
        "$systemctl_cmd" daemon-reload 2>/dev/null || true
        if [ -e "$module_path" ]; then
            "$systemctl_cmd" enable --now mechrevo-oem.service 2>/dev/null || \
                echo "mechrevo: could not enable mechrevo-oem.service" >&2
        else
            echo "mechrevo: INOU module is unavailable; OEM controls remain disabled." >&2
        fi
        ;;
    remove)
        "$systemctl_cmd" stop mechrevo-oem.service 2>/dev/null || true
        "$systemctl_cmd" disable mechrevo-oem.service 2>/dev/null || true
        "$systemctl_cmd" daemon-reload 2>/dev/null || true
        ;;
    *)
        echo "usage: $0 {install|remove}" >&2
        exit 2
        ;;
esac
