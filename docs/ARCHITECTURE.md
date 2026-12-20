# Drosh architecture

This document states the rules that hold today. It describes the current tree,
not the end state; the target structure and the phase plan that reaches it live
in `KOTLIN-STRUCTURE-PLAN.md`. Where the two differ, this document is the
enforced present and the plan is the direction.

## 1. Modules

| Module | Owns | Must not know |
|---|---|---|
| `:app` | Application, Activity, NavHost, services, notifications, Hilt wiring | screen internals, feature logic |
| `:core` | Android context helpers, locale catalogs, plain palette values, TOML parser, notification constants | Compose, `:domain`, any feature |
| `:domain` | models, ports, use cases | Android, any Drosh module |
| `:data` | Room, DataStore, settings persistence, vault, backups, update download, remote catalogs | Compose, feature UI |
| `:linux` | rootfs, bootstrap, chroot, guest launcher, rootfs archive | sessions, engine, UI, data |
| `:terminal` | the engine half (JNI surface, render loop, input encoding, surface view) and the session half (session lifecycle, panes, blocks, shell integration) | Compose |
| `:ui` | Compose design system plus the terminal, settings, onboarding, lock and backup screens | `:terminal`, `:features:*` |
| `:theme` | Compose colors, font family and theme entry point | anything but `:core` |
| `:features:agent` | agent chat feature (scheduled for deletion) | — |
| `:features:terminal` | terminal feature: route, input bar, panes, session grid, sheets | `:data`, `:app` |
| `:features:ssh` | SSH feature (scheduled for deletion) | — |
| `:features:editor` | code editor feature (scheduled for deletion) | — |

`native/` is a separate Cargo crate (VT core, renderer, JNI exports), not a
Gradle module. Its JNI symbol names and Kotlin `external` declarations must
match; `tools/check-jni-symbols.py` checks that.

Known debt, recorded as ratchet entries in `android/build.gradle.kts`:

- `:data` imports `:terminal` and depends on `:linux` and `:features:agent`.
- The engine/session split inside `:terminal` is a package rule, not a module
  boundary.

## 2. Dependency graph

```
:app ──► :core :domain :data :terminal :linux :ui :theme :features:{agent,ssh,editor,terminal}
:features:terminal ──► :domain :terminal :linux :ui :core :theme
:features:agent    ──► :domain :core :ui :theme :terminal :linux
:features:ssh      ──► :domain :ui :theme :core :terminal
:features:editor   ──► :domain :core :theme
:terminal ──► :domain :linux :core
:linux    ──► :domain
:data     ──► :domain :core :terminal :linux :features:agent
:ui       ──► :domain :core :theme
:theme    ──► :core
:core     ──► (nothing)
:domain   ──► (nothing)
```

## 3. Enforced boundaries

The source of truth for the rules is `android/build.gradle.kts`; do not copy
the rule list or its debt numbers into this document.

- `boundaryRules` — `module|forbidden-package-prefix|allowed`. A module's
  `src/main` must not import a forbidden package more often than `allowed`.
  `allowed` is a ratchet: the PR that removes imports lowers the number, and no
  PR raises it without recording why.
- `internalRules` — `source package|forbidden package` for rules inside one
  module. Today only the engine half of `:terminal` is constrained this way.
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
