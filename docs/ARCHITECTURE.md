# Drosh architecture

This document states the rules that hold today. It describes the current tree,
not the end state; the target structure and the phase plan that reaches it live
in `KOTLIN-STRUCTURE-PLAN.md`. Where the two differ, this document is the
enforced present and the plan is the direction.

## 1. Modules

| Module | Owns | Must not know |
|---|---|---|
| `:app` | Application, Activity, NavHost, services, notification constants, Hilt wiring | screen internals, feature logic |
| `:core` | Android context helpers, locale catalogs, plain palette values | Compose, `:domain`, any feature |
| `:domain` | models, ports, use cases | Android, any Drosh module |
| `:data` | Room, DataStore, TOML parser, settings persistence, vault, backups, update download, remote catalogs | Compose, feature UI |
| `:linux` | rootfs, bootstrap, chroot, guest launcher, rootfs archive | sessions, engine, UI, data |
| `:terminal:engine` | JNI bindings (ffi), render loop, protocol, input encoding, surface view, engine callbacks | sessions, linux, data, UI, Compose |
| `:terminal:session` | session lifecycle, panes, blocks, shell integration, guest commands | Compose, data, UI, app |
| `:designsystem` | Compose components, glass, icons, menus, app theme, font/locale resources, IME/window interop | `:terminal:*`, `:feature:*`, screens, ViewModels |
| `:feature:terminal` | terminal route, find bar, selection, topbar, session grid, panes, block mode, input bar, browser sheet | `:data`, `:app` |
| `:feature:settings` | settings home/categories, theme/font stores, language, key-row editor, updates/backup UI | `:terminal:*`, `:linux`, `:data`, `:app`, other features |
| `:feature:onboarding` | setup flow, recovery, splash, distro picker, onboarding components | `:terminal:*`, `:data`, `:app`, other features |
| `:feature:lock` | PIN entry screen and its state | `:terminal:*`, `:linux`, `:data`, `:app`, other features |

`native/` is a separate Cargo crate (VT core, renderer, JNI exports), not a
Gradle module. Its JNI symbol names and Kotlin `external` declarations must
match; `tools/check-jni-symbols.py` checks that.

Known debt, recorded as ratchet entries in `android/build.gradle.kts`:

- `:data` imports `:terminal:engine` and `:terminal:session` (the ratchet in
  `boundaryRules` allows 12) and depends on `:linux`. Clearing those imports
  needs domain ports for the session coordinator, snippet store and engine
  diagnostics/bench; that is deferred to the code-quality plan.
- `:designsystem` still carries the R/string/font resources every feature
  imports; there is no separate resources module.

## 2. Dependency graph

```
:app ──► :core :domain :data :terminal:engine :terminal:session :linux :designsystem
         :feature:terminal :feature:settings :feature:onboarding :feature:lock
:feature:terminal   ──► :domain :terminal:engine :terminal:session :linux :designsystem :core
:feature:settings   ──► :domain :designsystem :core
:feature:onboarding ──► :domain :designsystem :core :linux
:feature:lock       ──► :domain :designsystem
:terminal:session   ──► :domain :terminal:engine :linux
:terminal:engine    ──► :domain
:linux              ──► :domain
:data               ──► :domain :core :terminal:engine :terminal:session :linux
:designsystem       ──► :domain :core
:core               ──► (nothing)
:domain             ──► (nothing)
```

## 3. Enforced boundaries

The source of truth for the rules is `android/build.gradle.kts`; do not copy
the rule list or its debt numbers into this document.

- `boundaryRules` — `module|forbidden-package-prefix|allowed`. A module's
  `src/main` must not import a forbidden package more often than `allowed`.
  `allowed` is a ratchet: the PR that removes imports lowers the number, and no
  PR raises it without recording why.
- `plannedModules` — modules the plan expects but that do not exist yet; a rule
  may name one and the checker then asserts it is still absent.
- `tools/check-module-imports.py` — the other half: every `dev.drosh.*` import
  must be resolvable from the importing module's declared dependencies.
- `tools/check-kotlin-layout.py` — package matches directory, no banned file
  suffix, no duplicate source basenames.
- `tools/check-jni-symbols.py` — Kotlin `external fun` declarations line up
  with Rust JNI exports.

`./gradlew checkModuleBoundaries` runs the Gradle check and is wired into
`check`; CI runs it with the unit tests. `tools/check-fast.sh` runs the Python
checkers without an Android SDK.

## 4. Naming and comments

The naming contract is `KOTLIN-STRUCTURE-PLAN.md` §6 and applies to every new
or moved file:

- file name = its single public top-level type; package = directory;
- suffix states the role (suffix table in the plan); banned suffixes include
  `Manager`, `Impl`, `Helper`, `Util`, `Wire`, `Handler` (gated by
  `check-kotlin-layout.py`) and the wider list in the plan;
- vendor and mechanism names do not enter type names (`Ghostty*`, `Native*`,
  `Termux*`, `Proot*`, `IrisCode*`).

The comment policy is `KOTLIN-STRUCTURE-PLAN.md` §7 and applies to every file
this work touches: KDoc is a contract (type ≤ 6 lines, member ≤ 3 lines); no
history or provenance (`removed`, `used to`, `Ported from`, `Inspired by`,
`Adapted for`); no commented-out code; `TODO` only with an issue number; no
`UNTESTED` markers. `tools/check-kotlin-layout.py` prints a non-gating report
for comment ratio and banned phrases; a repo-wide sweep is deferred.

## 5. Size budget

No Kotlin source file over 700 lines. A file already over the budget may not
grow, and no new file starts over it. The overruns that are deliberately
deferred to the code-quality plan are listed in `KOTLIN-STRUCTURE-PLAN.md` §9;
this document keeps no snapshot list. For the current set:

```bash
find android -path '*/build' -prune -o -name '*.kt' -print0 \
  | xargs -0 wc -l | awk '$1 > 700 && $2 != "total"' | sort -rn
```
