# Drosh setup flavour: pacman (Arch Linux ARM).
#
# Prepended to setup.sh on stdin. It defines the four package-manager facts the
# distro-independent body needs, and nothing else.

drosh_repository_file=/etc/pacman.d/mirrorlist

drosh_write_repositories() {
    rm -f "$drosh_repository_file"
    printf '%s\n' "$DROSH_REPOSITORIES" > "$drosh_repository_file"
}

drosh_refresh_packages() {
    pacman -Sy --noconfirm --quiet
}

drosh_ensure_package() {
    local package="$1"
    if command -v "$package" >/dev/null 2>&1; then
        return 0
    fi
    pacman -Sy --noconfirm --needed "$package"
}
