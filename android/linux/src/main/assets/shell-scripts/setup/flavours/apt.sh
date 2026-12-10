# Drosh setup flavour: apt (Ubuntu, Debian).
#
# Prepended to setup.sh on stdin. It defines the four package-manager facts the
# distro-independent body needs, and nothing else.

drosh_repository_file=/etc/apt/sources.list

# Newer Ubuntu images ship a deb822 sources file next to the classic one.
# Removing it keeps the .list written here the only source apt sees on the
# ports architectures.
drosh_write_repositories() {
    rm -f /etc/apt/sources.list.d/ubuntu.sources
    rm -f "$drosh_repository_file"
    printf '%s\n' "$DROSH_REPOSITORIES" > "$drosh_repository_file"
}

drosh_refresh_packages() {
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
}

drosh_ensure_package() {
    local package="$1"
    if command -v "$package" >/dev/null 2>&1; then
        return 0
    fi
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    apt-get install -y -qq "$package"
}
