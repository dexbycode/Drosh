# Kotlin Structure Plan — the tree we want, and how we get there

> **For agentic workers:** this plan is executed phase by phase. Each phase is one
> branch and one PR, based on `main` (see §10 for the base-branch note). Steps use
> checkbox (`- [ ]`) syntax. Do not start a phase before the previous one is merged.

**Goal:** Rebuild Drosh's Kotlin tree so that every module, package, file and type
name states its responsibility. Remove the agent, SSH and editor features
completely, split the terminal into an engine half and a session half, extract the
settings, onboarding and lock screens out of `:ui`, and leave `:ui` as a real
design system. Code that is merely *moved* keeps its behaviour; code quality work
(god-file splits, function rewrites, test backfill) is explicitly deferred.

**Scope of this plan:** structure only — modules, folders, packages, file names,
type names, deletions and the dependency graph. Behaviour must not change except
where a deleted feature is removed.

**Explicitly deferred:** splitting `TerminalSessionCoordinator` (2,861 lines),
`TerminalSurfaceView` (1,857), `TerminalReadyScreen` (1,722), `AppDataBackup`
(1,211), `MainActivity` (1,086), the settings screen files, and
`SessionManagerAdapter`; function-size/signature cleanups; `Result` types;
repo-wide comment rewrite; test backfill; threading and error-model docs. These
have their own plan later (§9).

**Non-goals:** new features, UI redesign, changes to the Rust crate beyond the
JNI class paths named in §5, and settings schema changes beyond removing keys for
deleted features.

---

## 1. Decisions (locked)

| Decision | Value | Why |
|---|---|---|
| Feature modules | `:feature:<name>` (singular) | Standard Android multi-module naming; the packages are already `dev.drosh.feature.*` |
| Terminal modules | `:terminal:engine` + `:terminal:session` | The package rule already exists (`internalRules`); a module makes it compile-enforced |
| Shared UI | `:ui` → `:designsystem`, no screens | A module named after a layer attracts screens; a module named after its job does not |
| Theme | `:theme` deleted; values in `:core/palette`, Compose theme in `:designsystem` | 2 files / 347 lines do not justify a module; the engine needs the values without Compose |
| TOML | `:core/toml` → `:data/toml` | Only `:data` reads TOML |
| Android notification constants | `:core/TerminalConstants` → `:app` | Only the app's services use them |
| Backup UI | inside `:feature:settings` (`settings/backup`) | One route, launched from settings; a module for four files is overhead |
| Session UI | inside `:feature:terminal` | With the agent removed, no second feature uses it; no `:sessions` module |
| Names | Role-based suffixes (§6); no vendor/mechanism prefixes (`Ghostty`, `Native`, `Termux`, `Proot`, `IrisCode`) in type names | A type name must say what it does, not who supplies it |
| Comments | Contract-only (§7) | 29% of the Kotlin tree is comments; history lives in docs |
| Working mode | ponytail `lite`: smallest change that fully works; name what was skipped | Prevents scope creep during a large mechanical move |

---

## 2. Why — the measured case

Not taste. The current tree, measured on `d077071c` (the tip this plan is based on):

| Fact | Evidence |
|---|---|
| `:ui` is not a layer; it is six features in a coat | 99 files / 22,923 lines: `session` 22, `settings` 19, `setup` 24 (4 packages), `block` 5, `backup` 4, `pane` 3, `input` 3, `components` 9 |
| `:data` depends on features and runtime | `build.gradle.kts` depends on `:terminal`, `:linux`, `:features:agent`; `BindingsModule` binds `AgentLoop` (feature impl); 16 `data → terminal` imports in the boundary baseline |
| One class holds a session manager, telemetry and Room reconciliation | `data/session/SessionManagerAdapter.kt` (559 lines) + `/proc` CPU/RAM parsing |
| The engine/session split is only a script rule | `:terminal` holds `engine/*` and `session/*`; `internalRules` exists because the compiler does not see the boundary |
| The coordinator is a subsystem pretending to be a class | `TerminalSessionCoordinator.kt` 2,861 lines, 106 functions: panes, tabs, settings application, blocks, clipboard, snippets, guest commands, view registry, SSH sessions |
| The UI screen is too | `TerminalReadyScreen.kt` 1,722 lines / 10 functions (≈172 lines each) |
| A dead abstraction survives for a deleted implementation | `TerminalFindSource`/`TerminalFindKind`/`TerminalAppearanceKind`/`TerminalAppearanceSource` with `TERMUX` members and “removed — engine is the only terminal now” comments |
| Dead/legacy code is shipped | `BlockEventBridge` deprecated alias (7 call sites), `viewForPane` returning null, `updateProotStartCommand`, `BenchmarkLog`, `ExtraKeysView`, `SafetyDecision` |
| Names do not describe their files | ≈60 files have more than one public top-level type; `DroshSettings.kt` has 12, `BackupContract.kt` 7, `LlmProvider.kt` 6 |
| Flat packages hide the areas | `domain.agent` 41, `terminal.session` 36, `feature.agent.ui` 31, `ui.session` 24, `feature.terminal` 24, `domain.terminal` 21, `domain.settings` 20, `ui.settings` 19 |
| 15 files break the 700-line budget | coordinator 2,861; surface 1,857; ready screen 1,722; backup 1,211; agent chat VM 1,148; activity 1,086; settings components 906; attach sheet 906; session 886; settings-you 858; archive writer 856; category screens 753; block screen 734; selection 728; agent pills 708 |
| The architecture doc's overrun list is stale | §5 still lists `TerminalScreen` at 2,203 (now 265), `AgentChatScreen` at 2,133 (now 600), `SettingsCategories` at 1,122 (now 70) |
| Comments carry history and test debt | 27,160 comment lines of 94,587 (29%); 38 `UNTESTED`, 74 “removed”, 14 “Ported from”, 19 “Inspired by”, 16 “Adapted for”, 9 `TODO` |
| `:app` owns a feature screen | `app/.../ui/updates/UpdatesCategory.kt` + its `UpdatesViewModel` and private `SharedPreferences` |
| The build registers a plugin that does not exist | `build-logic/build.gradle.kts:65` registers `dev.drosh.ModuleBoundaryPlugin`; no such source file exists |
| JNI references class paths by string | `native/src/clipboard.rs:37` → `dev/drosh/ClipboardSink`; `native/src/bell.rs:25` → `dev/drosh/TerminalBell` |

Deleting agent, SSH and editor removes roughly 28–30k lines (agent 24,526 incl.
tests, SSH 409, editor 788, plus domain/data and UI tails), leaving ≈65k lines —
small enough that 12 single-purpose modules are affordable.

---

## 3. Target module graph

```
:app ───────────────► everything (composition root only)
 │
 ├── :feature:terminal ─► :terminal:session, :terminal:engine, :designsystem, :linux, :domain
 ├── :feature:settings ─► :designsystem, :core, :domain
 ├── :feature:onboarding ► :designsystem, :core, :domain, :linux
 ├── :feature:lock ─────► :designsystem, :domain
 │
 ├── :terminal:session ─► :terminal:engine, :linux, :domain
 ├── :terminal:engine ──► :domain (no linux, no session, no Compose)
 ├── :linux ────────────► :domain
 ├── :data ─────────────► :domain, :core
 ├── :designsystem ─────► :core, :domain
 ├── :core ─────────────► (nothing — Android platform helpers only)
 └── :domain ───────────► (nothing — pure Kotlin)
```

| Module | Owns | Must not know |
|---|---|---|
| `:app` | Application, Activity, NavHost, services, notifications, Hilt wiring | screens, feature logic |
| `:core` | Android context helpers, locale catalogs, plain palette values | Compose, `:domain`, any feature |
| `:domain` | models, ports, use cases | Android, any Drosh module |
| `:data` | Room, DataStore, TOML, vault, backups, update download, remote catalogs | Compose, any feature, `:terminal`, `:linux` |
| `:linux` | rootfs, bootstrap, chroot, archive | sessions, UI |
| `:terminal:engine` | JNI surface, render loop, protocol, input encoding, surface view, diagnostics | session policy, linux, data, UI |
| `:terminal:session` | session lifecycle, panes, tabs, blocks, shell integration, guest commands | Compose, `:data`, `:designsystem`, `:app` |
| `:designsystem` | Compose components, glass, icons, menus, app theme, locale composition, IME/window interop | screens, ViewModels, `:terminal` |
| `:feature:terminal` | terminal route, find bar, selection, topbar, session grid, sheets, input bar, block mode | `:data` (talk to ports), `:app` |
| `:feature:settings` | settings home and categories, themes, fonts, updates, backup/restore | `:terminal`, `:app` |
| `:feature:onboarding` | setup flow, recovery, splash, distro picker | `:terminal`, `:app` |
| `:feature:lock` | PIN entry screen and its state | `:terminal`, `:app` |

Enforced by `checkModuleBoundaries` (root `build.gradle.kts`). The
`internalRules` block goes away: the engine/session boundary becomes a module
boundary.

---

## 4. Target folder structure

Modules are Gradle projects; the tree below is `android/`. Files named are the
ones that exist today after the deletions; **files that are not renamed keep
their names**. No file is split in this plan (§9).

```
android/
├── settings.gradle.kts
├── build.gradle.kts                  boundaryRules rewritten; internalRules removed
├── build-logic/                      stale ModuleBoundaryPlugin registration removed
│
├── app/src/main/kotlin/dev/drosh/
│   ├── DroshApplication.kt
│   ├── MainActivity.kt
│   ├── di/  AppBindingsModule.kt, TerminalModule.kt
│   ├── document/ DroshDocumentsProvider.kt
│   ├── service/ TerminalService.kt, SetupForegroundService.kt, TerminalWakeLock.kt,
│   │            TerminalNotifications.kt        (was core/TerminalConstants)
│   └── overlay/ ServiceOverlayController.kt
│
├── core/src/main/kotlin/dev/drosh/core/
│   ├── android/  ContextExtensions.kt
│   ├── locale/   AppLocale.kt, LanguageOption.kt, LanguageCatalog.kt, ShellLocaleCatalog.kt
│   └── palette/  DroshPalette.kt
│
├── domain/src/main/kotlin/dev/drosh/domain/
│   ├── UrlDetector.kt
│   ├── backup/    BackupContract.kt
│   ├── block/     Block.kt, BlockEngineState.kt, BlockEvent.kt, BlockMetrics.kt,
│   │              BlockRepository.kt, BlockState.kt, CommandBoundary.kt,
│   │              CommandBoundaryDetector.kt, ShellPhase.kt, ShellState.kt,
│   │              ShellStateSource.kt, StyledText.kt
│   ├── file/      GuestFileRepository.kt
│   ├── font/      FontStore.kt
│   ├── input/     ExtraKey.kt, ExtraKeyBarLayout.kt, HardwareKeyboardPresence.kt,
│   │              ImePresence.kt, InputIntent.kt, InputPreferencesRepository.kt,
│   │              SendKeyIntentUseCase.kt, StickyModifierState.kt, SubmitRawByteUseCase.kt
│   ├── session/   DeviceIdentity.kt, ObserveActiveSessionUseCase.kt, PersistentSessionStore.kt,
│   │              ResourceSnapshot.kt, SessionGridLayoutStore.kt, SessionNames.kt,
│   │              SessionProcessInfo.kt, SessionRepository.kt, SessionSnapshot.kt,
│   │              SessionTelemetry.kt
│   ├── settings/  AboutInfo.kt, ApplyThemeUseCase.kt, BackgroundImageStore.kt,
│   │              DroshSettings.kt, DroshTheme.kt, GuestIsolation.kt, KeyboardActivation.kt,
│   │              MotdDefaults.kt, MotdMode.kt, PinLockRepository.kt, SettingsRepository.kt,
│   │              SettingsStore.kt, SleepPolicy.kt, TerminalConfig.kt, TerminalPaletteTable.kt,
│   │              TerminalPreferences.kt, ThemeRepository.kt, TopBarMode.kt
│   └── terminal/  BackgroundSetup.kt, BootstrapProgress.kt, BootstrapStep.kt, CommandState.kt,
│                  DistroManifest.kt, ObserveBootstrapUseCase.kt, ObserveFirstLaunchUseCase.kt,
│                  PaneLayout.kt, PaneLayoutRepository.kt, PaneSessionBinder.kt, PaneSlot.kt,
│                  RootfsDownloadProgress.kt, SetupPreferences.kt,
│                  SubmitBlockCommandUseCase.kt, SystemOverlayController.kt, TerminalZoom.kt,
│                  TriggerBootstrapUseCase.kt
│
├── data/src/main/kotlin/dev/drosh/data/
│   ├── backup/         AppDataBackup.kt, BackupManifestJson.kt, FileBackupRepository.kt
│   │   └── termux/     DotfileAdapter.kt, TermuxMigrationImporter.kt, TermuxPackageMap.kt
│   ├── block/          InMemoryBlockRepository.kt, TrafficStatsCollector.kt
│   ├── di/             ApplicationScope.kt, ApplicationScopeModule.kt, DatabaseModule.kt,
│   │                   DomainBindingsModule.kt, NetworkModule.kt, SecurityModule.kt,
│   │                   TerminalInputModule.kt
│   ├── file/           RootfsGuestFileRepository.kt
│   ├── font/           FileFontRepository.kt
│   ├── input/          AndroidHardwareKeyboardPresence.kt, AndroidImePresence.kt,
│   │                   SettingsInputPreferencesRepository.kt, TerminalSubmitRawByteUseCase.kt
│   ├── local/          DroshDatabase.kt, DroshDataStore.kt
│   ├── session/        RoomSessionRepository.kt, SessionDao.kt, SessionEntity.kt,
│   │                   DataStorePersistentSessionStore.kt, DataStoreSessionGridLayoutStore.kt,
│   │                   DataStoreDeviceIdentityRepository.kt, WikidataDeviceVisualRepository.kt,
│   │                   DefaultObserveActiveSessionUseCase.kt, SessionManagerAdapter.kt  (split deferred)
│   ├── settings/       DataStoreFirstLaunchRepository.kt, DataStorePinLockRepository.kt,
│   │   │               FileBackgroundImageStore.kt, TomlSettingsRepository.kt
│   │   └── toml/       DroshSettingsToml.kt, SettingsPaths.kt, StoredLocaleReader.kt,
│   │                   TomlSettingsStore.kt
│   ├── state/          CommandStateBus.kt, CommandStateProvider.kt
│   ├── terminal/       BootstrapObserver.kt, DataStorePaneLayoutRepository.kt,
│   │                   TerminalSubmitBlockCommandUseCase.kt, TriggerBootstrap.kt
│   ├── theme/          ApplyTheme.kt, FileThemeRepository.kt, ThemeToml.kt
│   ├── toml/           TomlDocument.kt, TomlParseException.kt        (was core/toml)
│   ├── update/         ApkRepository.kt, ChrootNgRepository.kt, ComponentId.kt,
│   │                   ComponentLoader.kt, ComponentRelease.kt, ComponentStore.kt,
│   │                   UpdateRepository.kt, UpstreamVtRepository.kt  (was terminal/engine/update)
│   └── workspace/      WorkspaceEntity.kt
│
├── linux/src/main/kotlin/dev/drosh/linux/
│   ├── backup/     RootfsArchiveReader.kt, RootfsArchiveWriter.kt
│   ├── bootstrap/  BootstrapStatePort.kt, UbuntuBootstrap.kt, UbuntuSetupState.kt
│   ├── chroot/     ChrootNgRunner.kt, GuestAccountEnvironment.kt, GuestIsolationOverride.kt,
│   │               GuestSessionUser.kt
│   ├── guest/      GuestLauncher.kt
│   ├── rootfs/     NativeRootfs.kt, ProvisioningFlavour.kt, RootfsInstaller.kt
│   └── native/     NativeRootfsBindings.kt
│
├── terminal/
│   ├── engine/src/main/kotlin/dev/drosh/terminal/engine/
│   │   ├── callback/    ClipboardSink.kt, TerminalBell.kt     (was dev.drosh root package)
│   │   ├── ffi/         SessionBindings.kt, SelectionBindings.kt, SearchBindings.kt,
│   │   │                InputBindings.kt, PtyBindings.kt, FontBindings.kt,
│   │   │                RendererBindings.kt, LibraryLoader.kt, SmokeCheck.kt
│   │   ├── render/      RenderCommand.kt, TerminalRenderLoop.kt, RenderLoop.kt
│   │   ├── surface/     TerminalSurfaceView.kt, TerminalMouse.kt
│   │   ├── input/       TerminalInputView.kt, PinchMachine.kt, ScrollMachine.kt,
│   │   │                SelectionText.kt, SelectionSnapshot.kt, InputStats.kt
│   │   ├── layout/      LayoutMachine.kt, SizeInfo.kt
│   │   ├── protocol/    Frame.kt, FrameBuilder.kt, FrameFormat.kt
│   │   ├── font/        TerminalFont.kt
│   │   ├── diagnostics/ EngineDiagnostics.kt
│   │   ├── bench/       FrameStats.kt, RenderBench.kt
│   │   ├── shell/       ShellPromptScanner.kt
│   │   └── guest/       ChrootProbe.kt, Rootfs.kt, TarExtractor.kt
│   │
│   └── session/src/main/kotlin/dev/drosh/terminal/session/
│       ├── TerminalSessionCoordinator.kt   (split deferred)
│       ├── TerminalEngine.kt, EnginePane.kt, LiveSession.kt, ShellSession.kt,
│       ├── RenderedSession.kt, SessionRecord.kt, SessionLifecycleListener.kt,
│       ├── PaneState.kt, ExtraKeyState.kt, TopBarVisibility.kt, SnippetStore.kt,
│       ├── GuestEntry.kt, EnginePalette.kt, LaunchSpec.kt, EngineShellStateSource.kt,
│       ├── block/       EngineBlockBridge.kt, BlockWireParser.kt, CommandActivityTracker.kt,
│       │                CommandStatePublisher.kt, ShellIntegration.kt, SessionTranscript.kt,
│       │                AnsiStripper.kt
│       └── input/       InputDispatcher.kt, InputModifiers.kt, SessionWriter.kt,
│                        TerminalWriter.kt, TerminalSendKeyIntentUseCase.kt
│
├── designsystem/src/main/kotlin/dev/drosh/designsystem/
│   ├── components/  ActionButton.kt (was AgentComponents),
│   │                SettingsSegmented.kt (shared with :feature:terminal)
│   ├── glass/       GlassModifiers.kt
│   ├── icons/       DroshIcons.kt
│   ├── menu/        DroshDropdownMenu.kt
│   ├── theme/       DroshAppTheme.kt, DroshColors.kt, DroshFontFamily.kt
│   ├── locale/      ProvideLocale.kt
│   └── ime/         KeyboardWindowMode.kt
│
└── feature/
    ├── terminal/src/main/kotlin/dev/drosh/feature/terminal/
    │   ├── TerminalScreen.kt, TerminalViewModel.kt
    │   ├── TerminalReadyScreen.kt    (split deferred), TerminalPaneBody.kt,
    │   │   TerminalSetupViews.kt, MotdBanner.kt, SystemStats.kt
    │   ├── topbar/      TerminalTopBar.kt, TerminalTopBarGlass.kt, TerminalGlass.kt
    │   ├── find/        TerminalSearchBar.kt, TerminalSearch.kt, TerminalSearchState.kt,
    │   │                SearchMatch.kt                    (find collapse — deferred)
    │   ├── selection/   TerminalSelectionOverlay.kt
    │   ├── appearance/  TerminalAppearance.kt, EngineAppearance.kt
    │   │                                                (kind collapse — deferred)
    │   ├── sessions/    SessionGridOverlay.kt, SessionCard.kt, SessionCardNames.kt,
    │   │                SessionDrag.kt, SessionGridState.kt, SessionGroupOverlay.kt,
    │   │                SessionSearchChip.kt, RenameSessionDialog.kt,
    │   │                SessionSwitcherViewModel.kt, ProcessesSheet.kt, ResourceMonitorSheet.kt,
    │   │                DeviceBadge.kt, DeviceIdentityViewModel.kt, ProgramGlyphMap.kt
    │   ├── session/     TerminalSessionSheet.kt
    │   ├── input/       FlatKeyBar.kt, ModifierPopup.kt, InputBarViewModel.kt
    │   ├── pane/        SplitPaneHost.kt, FloatingPane.kt, PaneLayoutViewModel.kt
    │   ├── block/       BlockScreen.kt, PromptBlock.kt, BlockInputField.kt,
    │   │                BlockEngineViewModel.kt, CommandPrediction.kt
    │   ├── browser/     WebViewSheet.kt
    │   └── link/        HyperlinkTap.kt
    │
    ├── settings/src/main/kotlin/dev/drosh/feature/settings/
    │   ├── SettingsHomeScreen.kt, SettingsViewModel.kt, SettingsCategoryScreen.kt,
    │   │   SettingsTransform.kt
    │   ├── SettingsCategoryScreens.kt (split deferred), SettingsComponents.kt (split deferred),
    │   │   SettingsYou.kt (split deferred), SettingsRows.kt (split deferred),
    │   │   SettingsTerminalSections.kt, SettingsAppearanceScreen.kt, SettingsBackgroundScreen.kt
    │   ├── theme/     ThemeStoreScreen.kt, ThemeStoreViewModel.kt
    │   ├── font/      FontStoreScreen.kt, FontStoreViewModel.kt
    │   ├── language/  LanguagePickerSheet.kt, ShellLocaleSheet.kt, WorkingDirectorySetting.kt
    │   ├── updates/   UpdatesScreen.kt, UpdatesViewModel.kt, SettingsUpdatesScreen.kt
    │   └── backup/    BackupRestoreRoute.kt, BackupRestoreScreen.kt, BackupRestoreViewModel.kt,
    │                  BackupStepLabels.kt
    │
    ├── onboarding/src/main/kotlin/dev/drosh/feature/onboarding/
    │   ├── SetupFlowScreen.kt, SetupWizardViewModel.kt, SetupScreen.kt, WelcomeScreen.kt,
    │   │   SetupRecoveryScreen.kt, BootstrapViewModel.kt, StepLabels.kt, SplashScreen.kt
    │   ├── components/ AccountSetupCard.kt, DistroPicker.kt, DistroSizeFormat.kt,
    │   │               LiveLogCard.kt, PillButton.kt, RecoveryActions.kt,
    │   │               RecoveryFailureBadge.kt, RecoveryLogPeek.kt, RootfsDownloadIndicator.kt,
    │   │               SetupHeader.kt, SetupProgressBar.kt, StepHistoryStack.kt,
    │   │               StepStateIcon.kt, WelcomeBrandMark.kt, WelcomeFeatureGrid.kt,
    │   │               WelcomeHero.kt, WormPageIndicator.kt
    │   └── theme/      SetupPalette.kt
    │
    └── lock/src/main/kotlin/dev/drosh/feature/lock/
        └── PinEntryScreen.kt
```

Notes:
- The `PillButton` name is kept in this plan; `Pill` is banned for *new* names,
  and renaming it is a code-quality task (§9).
- `SettingsCategories.kt` splits into `SettingsCategoryScreen.kt` +
  `SettingsTransform.kt` because it holds two unrelated declarations; together
  with extracting `SettingsSegmented` for `:designsystem`, these are the only file
  splits allowed before §9, and both are mechanical moves.
- Files under `:feature:*` that exist in `:ui` today move with their package
  rewritten (`dev.drosh.ui.*` → `dev.drosh.feature.*` / `dev.drosh.designsystem.*`).

---

## 5. Deletions

### 5.1 Agent (branch `refactor/remove-agent`)

Delete:
- `android/features/agent` (89 files / 24,526 lines incl. tests)
- `android/domain/.../agent` (29 / 4,243)
- `android/data/.../agent` (10 / 1,626)
- `data/di/CatalogModule.kt`; the `AgentLoop` binding in `data/di/BindingsModule.kt:288`
- agent entities/DAOs from `DroshDatabase.kt` **and a Room migration**; export the
  new schema under `android/data/schemas`; update `DroshDatabase.IDENTITY_HASH`
- agent keys in `DroshSettings` / `DroshSettingsToml` (unknown keys become a
  diagnostic per `docs/SETTINGS-PLAN.md`, never silently applied)
- `ui/components/AgentComponents.kt` (keep `ActionButton` → designsystem),
  `ui/components/Clipboard.kt`, `ui/session/AgentLogAttach.kt`
- the agent-only session-log chain: `ui/session/SessionLogSheet.kt`,
  `SessionLogControls.kt`, `SessionLogSource.kt`,
  `feature/terminal/TerminalSessionLogSource.kt` (only caller was `agent_chat`)
- `MainActivity` routes `agent_home`, `agent_chat/{chatId}` and their imports
- `:app` → `:features:agent` dependency; agent-only libraries: `diff-utils`,
  `okhttp-sse`, `haze` (declared but unused in `:ui` too), and
  `markdown-renderer` + `markdown-renderer-coil3` once the agent-serving markdown
  components are deleted: `ui/components/MarkdownConfig.kt`, `CodeBlockView.kt`,
  `CodePalette.kt`, `SyntaxHighlighter.kt`, `SyntaxLanguages.kt`, plus the
  `provideMarkdownTheme`/`provideCodePalette` calls in `DroshAppTheme`.
  `coil` stays: `DeviceBadge` uses it in settings and session UI.
- agent strings, tests and docs references

Gate: `:app` compiles, `:domain:test`, `:data:test`, `:ui:test` pass, Room
schema committed, no `dev.drosh.feature.agent`/`dev.drosh.domain.agent` references.

### 5.2 SSH (branch `refactor/remove-ssh`)

Delete:
- `android/features/ssh` (3 / 409)
- `android/domain/.../ssh` (7 / 155)
- `android/data/.../ssh` (8 / 382): vault, host/key DAOs+entities, repositories,
  `SshjSessionLauncher`
- SSH tables from `DroshDatabase` + migration + exported schema; SSH keys from
  settings; `sshj` dependency; `MainActivity` `ssh` route; SSH strings
- `TerminalSessionCoordinator.addSshSession` and its call sites

Gate: same as 5.1 plus `check-jni-symbols.py` (no native change expected).

### 5.3 Editor (branch `refactor/remove-editor`)

Delete:
- `android/features/editor` (6 / 788) and the `:app` dependency
- `app/di/EditorModule.kt`; `editor?guestPath` route and `openEditor`
  (`MainActivity` ~836/1004)
- `terminal/session/EditorRequestPublisher.kt`; `editorRequests` in
  `TerminalSessionCoordinator` (~161, 198, 1398, 2593); the `dedit` hook in
  `TerminalScreen.kt` (~62–81); `TerminalFileSheet.kt` if its only action was
  “open in editor” (verify)
- `sora-editor`, `sora-language-textmate`; editor strings; docs references

Gate: same as 5.1.

### 5.4 Dead code exposed by the deletions (branch `refactor/remove-dead-code`)

- `terminal/session/BlockEventBridge.kt` (deprecated alias; rename the 7 call
  sites to `EngineBlockBridge` and delete the file)
- `TerminalFindKind`/`TerminalFindSource` + `TerminalAppearanceKind`:
  collapse to the single engine implementation; delete the `TERMUX` members and
  the KDoc that describes them
- `SessionTranscript.Termux`, `TerminalAppearanceKind.TERMUX`,
  `TerminalFindKind.TERMUX` branches
- `TerminalSessionCoordinator.viewForPane` (`= null`), `updateProotStartCommand`
- `terminal/engine/bench/BenchmarkLog.kt`, `terminal/engine/input/ExtraKeysView.kt`,
  `domain/agent/Safety.kt` (last one goes with agent)
- `build-logic/build.gradle.kts:65` stale `ModuleBoundaryPlugin` registration
- commented-out code and stale KDoc references to Termux/agent/editor

Gate: compile + tests; `check-kotlin-layout.py` clean; no `@Deprecated` alias left.

---

## 6. Naming contract

Rules (extend `docs/ARCHITECTURE.md` §4):

1. File name = the single public top-level type. Two public types → two files,
   except a sealed hierarchy with nested variants.
2. Package = `dev.drosh.<module>.<area>`, area is a noun, never `impl`, `ui`,
   `common`, `helpers`, `misc`.
3. Suffix = role. One suffix per role; the same role never has two names.
4. Test file = `<Subject>Test`; one subject per file.
5. Vendor and mechanism names do not enter type names: no `Ghostty*`, `Native*`,
   `Termux*`, `Proot*`, `IrisCode*`. `libghostty-vt`, the `native/` crate and
   `UpstreamVtRepository` keep their names — they name a dependency, not a type.

| Role | Suffix | Example |
|---|---|---|
| External boundary contract | `*Port` | `RootfsArchivePort` |
| Data contract (domain); tech-prefixed implementation | `*Repository` | `SessionRepository` / `RoomSessionRepository` |
| File/key-value format store | `*Store` | `TomlSettingsStore` |
| Single operation | `*UseCase` | `ApplyThemeUseCase` |
| Room | `*Dao`, `*Entity` | `SessionDao` |
| Protocol/external system implementation | `*Adapter` | `AnthropicAdapter` (goes with agent) |
| Connection/object factory | `*Factory` | `SshSessionFactory` (goes with ssh) |
| Read-only adapter to an external origin (network/asset/system) | `*Source` | `ProviderCatalogSource` |
| Definition list | `*Catalog` | `LanguageCatalog` |
| Model ↔ text/bytes | `*Codec` | `AgentTodoCodec` (goes with agent) |
| Periodic measurement | `*Collector` | `SessionTelemetryCollector` |
| Pure decision logic | `*Policy` / `*Rules` / `*Limits` | `SleepPolicy` |
| Value types | `*Spec`, `*Options`, `*Config`, `*Request`, `*Result`, `*Snapshot`, `*State`, `*Event`, `*Warning` | `SessionSnapshot` |
| Lifecycle owner (delegates work to roles) | `*Coordinator` | `TerminalSessionCoordinator` |
| Live-object registry | `*Registry` | `SessionRegistry` |
| Two sides bound together | `*Binder` | `TerminalPaneBinder` |
| Settings applied to a target | `*Applier` | `EngineSettingsApplier` |
| Builds a command/output from parts | `*Builder` | `GuestCommandBuilder` |
| Event/data transfer between two subsystems | `*Bridge` | `EngineBlockBridge` |
| State producer | `*Tracker` | `CommandActivityTracker` |
| Starts/runs an external process | `*Launcher` / `*Runner` | `ChrootNgRunner` |
| Engine facade | `*Engine` | `TerminalEngine` |
| Native/FFI declaration surface | `*Bindings` | `SessionBindings` |
| Native callback receiver | `*Sink` | `ClipboardSink` |
| Callback interface | `*Listener` | `SessionLifecycleListener` |
| Android component | `*Activity`, `*Service`, `*Provider`, `*Application`, `*View`, `*Layout`, `*Renderer`, `*Surface` | `TerminalService` |
| Compose ↔ View/surface interop | `*Host` | `TerminalSurfaceHost` |
| Hilt module (one per file) | `*Module` | `DatabaseModule` |
| Route root composable | `*Screen` | `SettingsHomeScreen` |
| Screen state holder | `*ViewModel` | `TerminalViewModel` |
| UI-only state | `*UiState` | `EditorUiState` |
| Dialog / bottom sheet / item card / list row / bar / chip / badge / overlay / menu | `*Dialog`, `*Sheet`, `*Card`, `*Row`, `*Bar`, `*Chip`, `*Badge`, `*Overlay`, `*Menu` | `RenameSessionDialog`, `SessionCard`, `TerminalFindBar`→`TerminalSearchBar` |
| Icon set | `*Icons` | `DroshIcons` |
| Theme entry point | `*Theme` | `DroshAppTheme` |

Banned: `*Manager`, `*Impl`, `*Helper`, `*Util`, `*Wire`, `*Handler`,
`*Processor`, `*Wrapper`, `*Components`, `*Misc`, `*Common`, `*Shared`, `*Info`,
`*Data` (as a file suffix), `*Panel`, `*Pill`, `*Chrome`, `*Kind`/`*Type` when
only one real case exists.

Function rules: verb + object; no `handle/process/do/manage/perform`; no `get/set`
prefix for property-like access (`activeTabIndex`, not `getActiveTabIndexSnapshot`);
Boolean predicates start `is/has/can/should`; `Flow` producers start `observe`;
`suspend` only for I/O; public functions declare return types; no public mutable
`var` state.

### 6.1 Renames performed in this plan (mechanical, no behaviour change)

| Current | Target |
|---|---|
| `engine/native/NativeSession.kt` | `engine/ffi/SessionBindings.kt` |
| `engine/native/NativeSelection.kt` | `engine/ffi/SelectionBindings.kt` |
| `engine/native/NativeSearch.kt` | `engine/ffi/SearchBindings.kt` |
| `engine/native/NativeInput.kt` | `engine/ffi/InputBindings.kt` |
| `engine/native/NativePty.kt` | `engine/ffi/PtyBindings.kt` |
| `engine/native/NativeFont.kt` | `engine/ffi/FontBindings.kt` |
| `engine/native/NativeRenderer.kt` | `engine/ffi/RendererBindings.kt` |
| `engine/native/NativeLibraries.kt` | `engine/ffi/LibraryLoader.kt` |
| `engine/native/NativeRenderLoop.kt` | `engine/render/RenderLoop.kt` |
| `engine/native/NativeSmoke.kt` | `engine/ffi/SmokeCheck.kt` |
| `engine/shell/Scanner.kt` | `engine/shell/ShellPromptScanner.kt` |
| `engine/surface/TerminalSurface.kt` | `engine/surface/TerminalSurfaceView.kt` |
| `dev.drosh/ClipboardSink.kt` | `terminal/engine/callback/ClipboardSink.kt` |
| `dev.drosh/TerminalBell.kt` | `terminal/engine/callback/TerminalBell.kt` |
| `session/GhosttyTerminal.kt` | `session/EnginePane.kt` |
| `session/GhosttySession.kt` | `session/LiveSession.kt` |
| `session/SessionEntry.kt` | `session/SessionRecord.kt` |
| `session/EngineLaunch.kt` | `session/LaunchSpec.kt` |
| `session/SnippetsStore.kt` | `session/SnippetStore.kt` |
| `session/DroshShellIntegration.kt` | `session/ShellIntegration.kt` |
| `session/SessionLifecycleCallbacks.kt` | `session/SessionLifecycleListener.kt` |
| `feature/terminal/GhosttyTerminalHost.kt` | `feature/terminal/TerminalSurfaceHost.kt` |
| `feature/terminal/MotdWidget.kt` | `feature/terminal/MotdBanner.kt` |
| `feature/terminal/SystemInfo.kt` | `feature/terminal/SystemStats.kt` |
| `ui/session/SessionScreen.kt` | `feature/terminal/sessions/SessionGridOverlay.kt` |
| `ui/session/SessionSearchPill.kt` | `feature/terminal/sessions/SessionSearchChip.kt` |
| `ui/session/ProgramGlyphs.kt` | `feature/terminal/sessions/ProgramGlyphMap.kt` |
| `core/toml/TomlDocument.kt` | `data/toml/TomlDocument.kt` |
| `core/TerminalConstants.kt` | `app/service/TerminalNotifications.kt` |
| `core/DroshPalette.kt` | `core/palette/DroshPalette.kt` |
| `theme/DroshColors.kt`, `theme/DroshFontFamily.kt` | `designsystem/theme/…` |

JNI class paths that must change in `native/` in the same PR:
`native/src/clipboard.rs:37` and `native/src/bell.rs:25`.

### 6.2 Renames deferred to the code-quality plan

- `TerminalFindSource`/`TerminalFindKind`/`TerminalAppearanceSource`/
  `TerminalAppearanceKind` collapse (needs logic changes), including the
  `TerminalFindBar` → `TerminalSearchBar` rename so the names change together
- `SessionManagerAdapter` → lifecycle bridge + telemetry collector (split)
- `SettingsYou.kt`, `SettingsComponents.kt`, `SettingsCategoryScreens.kt`,
  `SettingsRows.kt` (split first, then name)
- `DroshSettings.kt` (12 types), `BackupContract.kt` (7), `LlmProvider.kt` (6,
  agent — deleted), `Tool.kt` (agent — deleted)
- `PillButton`, `TerminalSetupViews`, `SessionScreenChrome`, `AgentComponents`
  (deleted with agent)
- test files that host several subjects (`ToolSchemaTest.kt` etc.; agent tests go
  with agent)

---

## 7. Comment policy (contract-only)

Facts: 27,160 comment lines / 94,587 (29%); `:domain` 48%, `:linux` 40%,
`:terminal` 39%, `:features:terminal` 31%; longest single block 79 lines.

Rules:
1. KDoc is a contract, not an essay. Public type ≤ 6 lines, member ≤ 3 lines:
   one sentence of *what*, plus only the non-obvious invariants (thread,
   ownership/lifetime, units, ordering, security, failure shape).
2. No history or provenance in code: `removed`, `used to`, `the old`,
   `Ported from`, `Inspired by`, `Adapted for` move to `docs/` or an ADR.
3. No commented-out code. `TODO` only with an issue number.
4. No `UNTESTED` markers (38 today): write the test or open the issue.
5. If a name needs a paragraph, fix the name.
6. A file-level KDoc survives only when the file is more than one concept — which
   this plan removes, so most files lose theirs.
7. Rationale for a decision lives in one canonical place (`docs/ARCHITECTURE.md`
   or an ADR), never repeated across classes.
8. Scope: applied to files this plan moves or edits. A repo-wide sweep is
   deferred (§9). `tools/check-kotlin-layout.py` gains a **report** (not a gate)
   for comment ratio and banned phrases; the gate comes with the sweep.

---

## 8. Phases

Each phase: one branch, one PR, `main` never red. Gates run before the PR is
marked ready.

### P0 — Plan and contract (this document)
- [x] Write this plan
- [ ] Update `docs/ARCHITECTURE.md` §3 (module graph), §4 (naming, comment
      policy), §5 (real overrun list) in a docs PR
- [ ] Add `tools/check-kotlin-layout.py` report for comment ratio/banned phrases
- [ ] Delete the stale `ModuleBoundaryPlugin` registration

Gate: `check-fast.sh`, `check-kotlin-layout.py`.

### P1 — Remove agent
As §5.1. Branch `refactor/remove-agent`.
Gate: `:app` compiles; `:domain:test`, `:data:test`, `:ui:test`; Room schema
committed; `grep -r "feature.agent\|domain.agent\|data.agent"` empty.

### P2 — Remove SSH and editor
As §5.2 and §5.3 (two branches).
Gate: compile, tests, `check-jni-symbols.py`, no `sshj`/`sora` references.

### P3 — Dead code
As §5.4. Branch `refactor/remove-dead-code`.
Gate: compile, tests, no `@Deprecated` alias, `TerminalFindKind`/`AppearanceKind`
gone.

### P4 — Module names and small dissolutions
Branch `refactor/module-names`.
- `:features:*` → `:feature:*` (folders + `settings.gradle.kts`; packages already
  `dev.drosh.feature.*`)
- `:theme` deleted: `DroshPalette` → `:core/palette`; Compose theme files →
  `:ui/theme` (they move to designsystem in P7)
- `core/toml` → `data/toml`; `core/TerminalConstants` → `app/service/TerminalNotifications`
- `ui`/`data`/`app` dependencies updated

Gate: `checkModuleBoundaries`, `assembleDebug`, all unit tests.

### P5 — Split the terminal
Branch `refactor/terminal-split`.
- Create `:terminal:engine` and `:terminal:session` from today's `:terminal`
- Move `engine/update` → `:data/update`; `engine/native` → `engine/ffi` with the
  §6.1 renames; `ClipboardSink`/`TerminalBell` → `engine/callback` and update
  `native/src/clipboard.rs`/`bell.rs`
- Remove `internalRules`; add module boundary rules

Gate: compile, `check-jni-symbols.py`, Rust host tests if native touched, device
smoke for clipboard/bell (JNI class path change).

### P6 — Extract feature modules from `:ui`
Branches (one per step):
- P6a `:feature:settings` (settings screens, themes, fonts, language, updates,
  backup)
- P6b `:feature:onboarding` (setup, recovery, splash, components)
- P6c `:feature:lock` (PIN)
- P6d `:feature:terminal` (session grid, block, input, pane, browser, keyboard,
  search, motd leftovers)
- P6e rename `:ui` → `:designsystem`, move `DroshColors`/`DroshFontFamily`/
  `DroshAppTheme`, extract `SettingsSegmented` for terminal and settings, move
  `ActionButton`, delete agent markdown/code components

Gate: per step `checkModuleBoundaries`, compile, tests; final `:designsystem`
contains no `*Screen`/`*ViewModel`.

### P7 — Package and file moves, remaining renames
Branch `refactor/kotlin-names`.
- Apply §6.1 renames
- Move files to the package tree in §4
- `dev.drosh` root package gone outside `:app`
- Keep contents; no splitting

Gate: `check-kotlin-layout.py`, compile, tests.

### P8 — Boundaries and closeout
Branch `refactor/structure-closeout`.
- `boundaryRules`: debt zero (`data → terminal` 0, `ssh` rule gone); add rules for
  new modules; `plannedModules` empty
- Update `docs/ARCHITECTURE.md` module graph and size table; `CHANGELOG.md`
- Remove docs/plans references to deleted features

Gate: `./gradlew check`, `check-fast.sh`, device checklist.

---

## 9. Deferred — code quality (separate plan)

Do not perform these while executing this plan unless a file is being split by
its own PR:

1. Split `TerminalSessionCoordinator` into roles (registry, tabs, binder,
   settings applier, block bridge, guest command builder, pane view registry,
   clipboard controller, preview).
2. Split `TerminalSurfaceView`, `TerminalReadyScreen`, `AppDataBackup`,
   `SessionManagerAdapter`, `MainActivity`, settings screen files.
3. Function rules: ≤40 lines, ≤4 parameters, no boolean flags, sealed results
   instead of `Boolean + String?`, no public mutable `var` state.
4. Comment sweep across the tree + gate.
5. Test backfill for `:app`, `:feature:terminal`, `:designsystem`; convert the 38
   `UNTESTED` markers to tests or issues.
6. Threading/lifecycle doc (PTY reader, render thread, main; handle ownership).
7. Error model, logging levels, user-facing error strings.
8. String/i18n cleanup (hardcoded UI strings).
9. Accessibility pass on design-system components.

---

## 10. Verification commands

From `android/`:

```
tools/check-fast.sh
python3 tools/check-kotlin-layout.py
python3 ../tools/check-module-imports.py
ANDROID_HOME=/opt/android-sdk ./gradlew checkModuleBoundaries
ANDROID_HOME=/opt/android-sdk ./gradlew :<module>:test
ANDROID_HOME=/opt/android-sdk ./gradlew assembleDebug
```

From the repository root:

```
python3 tools/check-jni-symbols.py
cd native && cargo test --no-default-features
```

Room changes: `android/data/schemas` must be committed; CI rejects an
uncommitted schema and `DroshDatabase.IDENTITY_HASH` must be updated.

---

## 11. Risks and assumptions

| Risk | Mitigation |
|---|---|
| Room schema change on agent/ssh deletion | Write the migration, export the schema, update `IDENTITY_HASH`; never destructive fallback |
| User settings files contain removed keys | Reader reports a diagnostic and ignores them (SETTINGS-PLAN rule); never crash |
| JNI class paths (`ClipboardSink`, `TerminalBell`) | Update `native/src/clipboard.rs`/`bell.rs` in the same PR; device smoke required because `check-jni-symbols.py` checks function names, not classes |
| `:data` still imports `:terminal`/`:linux` after moves | The code moves to `:terminal:session`/`:linux` in P5; the boundary baseline goes to 0 in P8 |
| Deleting the session-log chain breaks a hidden caller | Verified by the P1 inventory; if a caller remains, move the interface to `:feature:terminal` instead of deleting |
| Build has no local NDK | Rust/Android cross-build stays in CI; host Rust tests only |
| This plan is based on the current stack, not `main` | `main` is 57 commits behind and lacks the tree described here; branch from the stack tip now, or rebase the docs PR onto `main` after the stack merges |
| Library removals (`haze`, `markdown-renderer`, `markdown-renderer-coil3`) | Verified: `haze` is agent-only and unused in `:ui`; the markdown chain exists only for the agent transcript. `coil` (`DeviceBadge`) and `lucide` (`DroshIcons`) stay. |

---

## 12. Definition of done

- 12 modules, each with one responsibility, `checkModuleBoundaries` green with no
  debt entries.
- No reference to agent, SSH or editor in Gradle, Kotlin, strings, schemas or docs.
- `:designsystem` contains no screen or ViewModel.
- `:terminal:engine` does not see `:terminal:session`, `:linux`, `:data` or Compose.
- Root `dev.drosh` package exists only in `:app`.
- The file and type rename table (§6.1) is applied; JNI paths match.
- Comment policy applied to every file touched; no `UNTESTED`, no history KDoc in
  touched files.
- All gates in §10 pass.