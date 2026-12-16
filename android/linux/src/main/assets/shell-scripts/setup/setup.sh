#!/usr/bin/env bash
# Drosh guest setup — the distro-independent half of provisioning.
#   setup.sh — runs INSIDE the guest via `bash -s` (see UbuntuBootstrap).
#
# Everything the terminal needs, in order: DNS and hosts, package sources, the
# unprivileged account and its sudo rule, the bash prompt and the completion
# marker. No shell choices or package profiles — bash is the only guest shell.
#
# The package-manager half is not here. A flavour fragment (see
# ProvisioningFlavour) is prepended on stdin and defines:
#
#   drosh_repository_file       the file the repository lines are written to
#   drosh_write_repositories    writes $DROSH_REPOSITORIES there
#   drosh_refresh_packages      makes the package index current
#   drosh_ensure_package NAME   installs NAME only when it is missing
#
# The rest of this script is identical for every distro, which is what keeps a
# new distro a fragment rather than a second script.
#
# Idempotent: every file is rewritten with a fixed value, an existing account
# is reused, and cleaning an already-empty cache is harmless, so re-running is
# safe. The password is read from a shell assignment prepended on stdin and
# never written to a Drosh-owned file; only chpasswd changes the guest's normal
# shadow entry.

set -euo pipefail

# IRIS_USERNAME is the pre-rename spelling, kept for an older caller. New
# callers send DROSH_*; the account record below is the session's source of
# truth for the ids that were actually available in this rootfs.
DROSH_USERNAME="${DROSH_USERNAME:-${IRIS_USERNAME:-user}}"
DROSH_PASSWORD="${DROSH_PASSWORD:-}"
DROSH_UID="${DROSH_UID:-1000}"
DROSH_GID="${DROSH_GID:-1000}"

# Do not let an environment value become a sudoers or chpasswd instruction.
# The domain form applies the same rules, but the guest is a second boundary.
if [[ ! "$DROSH_USERNAME" =~ ^[a-z_][a-z0-9_-]{2,31}$ ]]; then
    echo "setup: invalid Linux username" >&2
    exit 1
fi
case "$DROSH_USERNAME" in
    root|daemon|bin|sys|sync|games|man|lp|mail|news|uucp|proxy|www-data|backup|list|irc|nobody|ubuntu)
        echo "setup: refusing to provision a reserved Linux account" >&2
        exit 1
        ;;
esac
case "$DROSH_PASSWORD" in
    *$'\n'*|*$'\r'*)
        echo "setup: password contains an unsupported line break" >&2
        exit 1
        ;;
esac
if [[ ! "$DROSH_UID" =~ ^[0-9]+$ ]]; then DROSH_UID=1000; fi
if [[ ! "$DROSH_GID" =~ ^[0-9]+$ ]]; then DROSH_GID=1000; fi
DROSH_UID=$((10#$DROSH_UID))
DROSH_GID=$((10#$DROSH_GID))
if (( DROSH_UID < 1 || DROSH_UID > 60000 )); then DROSH_UID=1000; fi
if (( DROSH_GID < 1 || DROSH_GID > 60000 )); then DROSH_GID=1000; fi

echo "setup: writing network configuration..."
# The package-manager directory is the flavour's business, not this script's:
# the distributions do not share one.
mkdir -p /root /tmp
chmod 1777 /tmp

# The cloud rootfs ships a dangling resolv.conf symlink; replace it outright
# so a real regular file exists and the write below can never fail on it.
rm -f /etc/resolv.conf
cat > /etc/resolv.conf <<'RESOLV'
nameserver 8.8.8.8
nameserver 8.8.4.4
RESOLV

echo "iris-shell" > /etc/hostname

cat > /etc/hosts <<'HOSTS'
127.0.0.1 localhost iris-shell
::1 localhost ip6-localhost ip6-loopback
HOSTS

# The flavour owns the package-manager half; a caller that sent no repository
# lines keeps the rootfs's own sources.
if [[ -n "${DROSH_REPOSITORIES:-}" ]]; then
    echo "setup: writing package sources..."
    drosh_write_repositories
fi

echo "setup: provisioning Linux account ${DROSH_USERNAME}..."
created_account=0
if id "$DROSH_USERNAME" >/dev/null 2>&1; then
    # A retry must keep the account's real ids, not the ids requested by the
    # form. This also makes a restored rootfs self-describing.
    uid="$(id -u "$DROSH_USERNAME")"
    gid="$(id -g "$DROSH_USERNAME")"
    home="$(getent passwd "$DROSH_USERNAME" | cut -d: -f6)"
    if [[ ! "$home" =~ ^/[A-Za-z0-9._/-]+$ ]]; then
        home="/home/$DROSH_USERNAME"
    fi
else
    created_account=1
    home="/home/$DROSH_USERNAME"
    uid="$DROSH_UID"
    while getent passwd "$uid" >/dev/null 2>&1; do
        uid=$((uid + 1))
        if (( uid > 60000 )); then
            echo "setup: no free Linux uid is available" >&2
            exit 1
        fi
    done

    # Reuse a same-named group if the rootfs already has one. Otherwise find a
    # free gid; the stock ubuntu account commonly owns 1000 in cloud images.
    if getent group "$DROSH_USERNAME" >/dev/null 2>&1; then
        gid="$(getent group "$DROSH_USERNAME" | cut -d: -f3)"
    else
        gid="$DROSH_GID"
        while getent group "$gid" >/dev/null 2>&1; do
            gid=$((gid + 1))
            if (( gid > 60000 )); then
                echo "setup: no free Linux gid is available" >&2
                exit 1
            fi
        done
        groupadd --gid "$gid" "$DROSH_USERNAME"
    fi
    useradd --uid "$uid" --gid "$gid" --create-home \
        --home-dir "$home" --shell /bin/bash "$DROSH_USERNAME"
fi

mkdir -p "$home"
chown "$uid:$gid" "$home"
chmod 0755 "$home"

if [[ -n "$DROSH_PASSWORD" ]]; then
    # stdin, not argv: the password must not appear in a process listing.
    printf '%s:%s\n' "$DROSH_USERNAME" "$DROSH_PASSWORD" | chpasswd
elif (( created_account )); then
    # useradd already creates a locked password. Say so in the log rather than
    # inventing a password or writing an empty one when setup was resumed
    # without the in-memory form value.
    echo "setup: no password supplied; the account password remains locked"
fi

# Cloud images normally carry sudo. A minimal one may not; install it only in
# that case, through the distro's own package manager.
if ! command -v sudo >/dev/null 2>&1; then
    echo "setup: installing sudo..."
    drosh_ensure_package sudo
fi
# The app's small tar extractor preserves executable files but not special
# mode bits. chroot-ng's --setuid-root can only elevate a binary that still
# has its setuid bit, so restore the account tools the non-root session needs.
for privileged_tool in sudo su passwd; do
    tool_path="$(command -v "$privileged_tool" || true)"
    if [[ -n "$tool_path" && -f "$tool_path" ]]; then
        chmod 4755 "$tool_path"
    fi
done

# Pragmatic Phase 1 sudo policy: the guest is a single-user, app-owned
# environment, so the account may elevate without a second prompt. The account
# password is still real and is used by chpasswd/passwd; NOPASSWD avoids a PAM
# password path that cannot be answered reliably inside chroot-ng.
mkdir -p /etc/sudoers.d
cat > /etc/sudoers.d/90-drosh <<SUDOERS
# Drosh: one unprivileged account administers this app-owned guest.
$DROSH_USERNAME ALL=(ALL) NOPASSWD: ALL
SUDOERS
chmod 0440 /etc/sudoers.d/90-drosh

echo "setup: writing bash configuration for ${DROSH_USERNAME}..."
write_bashrc() {
    local target="$1"
    local account_home="$2"
    cat > "$target" <<BASHRC
# ─── Drosh .bashrc ───────────────────────────────────────────
export PS1="${DROSH_USERNAME}@drosh:\\w\\$ "
export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
export HOME=${account_home}
export TERM=xterm-ghostty
export COLORTERM=truecolor
export LANG=C.UTF-8
export TMPDIR=/tmp

# ─── Aliases ──────────────────────────────────────────────
alias ll='ls -la'
alias la='ls -A'
alias l='ls -CF'
alias ..='cd ..'
alias ...='cd ../..'
alias grep='grep --color=auto'
alias df='df -h'
alias du='du -h'

# ─── History ──────────────────────────────────────────────
HISTSIZE=5000
HISTFILESIZE=10000
HISTCONTROL=ignoreboth
shopt -s histappend histreedit histverify
BASHRC
}

# /root always exists in the rootfs; /home may not. Only .bashrc is written —
# no profile or install scripts are part of terminal setup.
write_bashrc /root/.bashrc /root
if [ -d /home ]; then
    write_bashrc /home/.bashrc /home
fi
write_bashrc "$home/.bashrc" "$home"
chown "$uid:$gid" "$home/.bashrc"

echo "setup: writing completion marker..."
MARKER_DIR=/var/lib/drosh
MARKER_FILE="$MARKER_DIR/.setup_complete"
mkdir -p "$MARKER_DIR"
# This is the account record ChrootNgRunner reads on the host. It deliberately
# contains no password or hash: the guest's own shadow is the only secret store.
cat > "$MARKER_DIR/session" <<SESSION
user=$DROSH_USERNAME
uid=$uid
gid=$gid
home=$home
SESSION
chmod 0644 "$MARKER_DIR/session"
# Record the install signature so the gate can tell a finished guest from
# one whose flag was written early.
{
    echo "drosh_setup_version=2"
    echo "completed_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo "abi=${ABI:-unknown}"
    echo "distro=${DROSH_DISTRO:-unknown}"
} > "$MARKER_FILE"

echo "setup: ok"
