#!/bin/sh
set -u

module=mechrevo_inou
name=mechrevo-inou
version=0.1.0
source_dir="/usr/src/$name-$version"
dry_run=${MECHREVO_DKMS_DRY_RUN:-0}

warn() {
    echo "mechrevo: $*" >&2
}

install_driver() {
    if [ "$dry_run" = 1 ]; then
        echo "dry-run: install $name/$version for $(uname -r)"
        return 0
    fi
    if ! command -v dkms >/dev/null 2>&1; then
        warn "DKMS is not installed; OEM hardware controls remain disabled."
        return 0
    fi
    if [ ! -f "$source_dir/dkms.conf" ]; then
        warn "DKMS source is missing at $source_dir; OEM hardware controls remain disabled."
        return 0
    fi
    # RPM upgrades do not execute the old package's final removal script.
    # Retire only the previous INOU registration, never unrelated DKMS modules.
    if dkms status -m "$name" -v 0.1.0-beta.1 2>/dev/null | grep -q .; then
        dkms remove -m "$name" -v 0.1.0-beta.1 --all ||
            warn "previous INOU registration could not be removed; check dkms status"
    fi
    kernel="$(uname -r)"
    if ! dkms status -m "$name" -v "$version" 2>/dev/null | grep -q .; then
        if ! dkms add -m "$name" -v "$version"; then
            warn "DKMS could not add $name/$version; OEM hardware controls remain disabled."
            return 0
        fi
    fi
    if [ ! -e "/lib/modules/$kernel/build" ]; then
        warn "kernel headers for $kernel are missing; OEM hardware controls remain disabled."
        return 0
    fi
    if dkms status -m "$name" -v "$version" -k "$kernel" | grep -q ': installed'; then
        # Package upgrades replace /usr/src/...; force a rebuild so a new
        # driver source is not hidden behind an existing DKMS record.
        if ! dkms build --force -m "$name" -v "$version" -k "$kernel"; then
            warn "DKMS could not rebuild $name/$version for $kernel; OEM hardware controls remain disabled."
            return 0
        fi
        if ! dkms install --force -m "$name" -v "$version" -k "$kernel"; then
            warn "DKMS could not reinstall $name/$version for $kernel; OEM hardware controls remain disabled."
            return 0
        fi
        return 0
    fi
    if ! dkms status -m "$name" -v "$version" -k "$kernel" | grep -q ': built' &&
       ! dkms build -m "$name" -v "$version" -k "$kernel"; then
        warn "DKMS could not build $name/$version for $kernel; OEM hardware controls remain disabled."
        return 0
    fi
    if ! dkms install -m "$name" -v "$version" -k "$kernel"; then
        warn "DKMS could not install $name/$version for $kernel; OEM hardware controls remain disabled."
        return 0
    fi
    # AUTOINSTALL in dkms.conf handles future kernels without rebuilding unrelated modules.
}

remove_driver() {
    if [ "$dry_run" = 1 ]; then
        echo "dry-run: remove $name/$version and $source_dir"
        return 0
    fi
    if command -v modprobe >/dev/null 2>&1; then
        modprobe -r "$module" 2>/dev/null || true
    fi
    if command -v dkms >/dev/null 2>&1 &&
       dkms status -m "$name" -v "$version" 2>/dev/null | grep -q .; then
        if ! dkms remove -m "$name" -v "$version" --all; then
            warn "DKMS could not remove $name/$version completely."
        fi
    fi
    # Only the package manager removes the files it owns in /usr/src.
}

case "${1:-}" in
    install) install_driver ;;
    remove) remove_driver ;;
    *)
        echo "usage: $0 {install|remove}" >&2
        exit 2
        ;;
esac
