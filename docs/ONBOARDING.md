# Onboarding — Phase 1

Phase 1 keeps the two-screen flow: **Welcome** and **Install**. The welcome
screen retains the eight capability cards and collects the Linux username and
password before the install starts. The install screen reports the existing
bootstrap pipeline; the recovery route remains the diagnostic path.

## Account and credential lifetime

`SetupPreferences` is an in-memory value. The password is not written to
DataStore, Room, saved instance state, an Intent, or a log. The setup service
receives the value through the process-scoped `BootstrapStatePort`.

`UbuntuBootstrap` sends the non-secret account values as chroot-ng `-E`
entries. The password is different: `-E` is host process argv, so the password
is shell-quoted and prepended to `setup.sh` on stdin. The script uses it only
with `chpasswd`, which updates the guest's normal `shadow` entry. No password
or hash is written to `/var/lib/drosh/session` or the completion marker.

If Android kills the process, the password is gone. A sticky service restart
therefore refuses to provision a default account when the guest is incomplete;
the next welcome screen collects the account again. A retry in the same process
retains the account until the install reaches Ready.

## Sudo and session identity

`setup.sh` creates (or reuses) the named non-root account, chooses free uid/gid
values when the requested ones are taken, writes the actual values to
`/var/lib/drosh/session`, and installs `/etc/sudoers.d/90-drosh`:

```text
<username> ALL=(ALL) NOPASSWD: ALL
```

**Phase 1 deliberately uses `NOPASSWD: ALL`.** The rootfs is an app-owned,
single-user guest, and a PAM password prompt is not a dependable interaction
under chroot-ng. The account still has a real password in `shadow`; NOPASSWD
only removes the second sudo prompt. This is a convenience/security trade-off
for the isolated guest, not a claim that the Android host is privileged.

`ChrootNgRunner` reads the session record and starts the login shell with
`--fake-id <uid>:<gid> --setuid-root --setgid-root`. Setuid binaries such as
`sudo` can then elevate on exec. Because the app's tar extractor does not
preserve special mode bits, `setup.sh` restores them on `sudo`, `su`, and
`passwd` after provisioning. The shell is started directly rather than via
`/bin/su -`: with a non-root fake real uid, shadow `su` and PAM `pam_rootok`
still see a non-root caller and would ask for a password even though the
setuid effective id is 0. Directly starting the shell gives the same account
identity without that prompt. A rootfs without the new session record retains
the legacy faked-root behavior.

Phase 2 (Rust rootfs/distro manifests) is intentionally not part of this change.
