// Root build file — applied to the root project only.
// Module-level configuration is delegated to convention plugins in build-logic/.
//
// Per AGENT.md §72–103 commit format and §107–135 architecture, no module
// should re-declare AGP / Compose / Hilt boilerplate. Each module's
// build.gradle.kts only declares:
//   - the Drosh convention plugin ids it needs
//   - the modules / catalog libraries it consumes
//   - module-specific options (namespace, test instrumentation, etc.)

plugins {
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.android.library) apply false
    alias(libs.plugins.kotlin.android) apply false
    alias(libs.plugins.kotlin.jvm) apply false
    alias(libs.plugins.kotlin.compose) apply false
    alias(libs.plugins.kotlin.serialization) apply false
    alias(libs.plugins.ksp) apply false
    alias(libs.plugins.hilt) apply false
    alias(libs.plugins.room) apply false
    alias(libs.plugins.detekt) apply false
    alias(libs.plugins.spotless) apply true
}

// Spotless — repository-wide code formatting checks.
// Convention plugins inherit formatting via `ktlint` automatically because
// Spotless is configured here at the root level.
configure<com.diffplug.gradle.spotless.SpotlessExtension> {
    kotlin {
        target("**/*.kt")
        targetExclude(
            "**/build/**",
            "**/build-logic/**/build/**",
            "**/.gradle/**",
        )
        ktlint(libs.versions.ktlint.get())
            .editorConfigOverride(
                mapOf(
                    "ktlint_standard_no-wildcard-imports" to "disabled",
                    "ktlint_standard_filename" to "enabled",
                    // Compose screens are PascalCase by convention, and ktlint's
                    // function-naming rule cannot tell a composable from an
                    // ordinary function. The rule stays off; the filename rule
                    // above still catches a file that disagrees with its class.
                    "ktlint_standard_function-naming" to "disabled",
                    // These are the "backing property / property naming" rules
                    // the Compose and ViewModel code already follows; they flag
                    // `_state` + `state` and Dp/Screen constants, which are the
                    // project's style, not violations.
                    "ktlint_standard_backing-property-naming" to "disabled",
                    "ktlint_standard_property-naming" to "disabled",
                    "ij_kotlin_imports_layout" to "*",
                ),
            )
        trimTrailingWhitespace()
        endWithNewline()
    }
    kotlinGradle {
        target("**/*.gradle.kts")
        ktlint(libs.versions.ktlint.get())
        trimTrailingWhitespace()
        endWithNewline()
    }
    format("misc") {
        target("**/*.md", "**/.gitignore", "**/*.toml")
        trimTrailingWhitespace()
        endWithNewline()
    }
}

// Convenience cleanup task — runs `clean` on all subprojects.
tasks.register<Delete>("cleanAll") {
    delete(rootProject.layout.buildDirectory)
    subprojects.forEach { sub ->
        dependsOn("${sub.name}:clean")
    }
}

// ── Module boundaries ────────────────────────────────────────────────────────
//
// Rules are specified in docs/ARCHITECTURE.md §3. The check lives here rather
// than in a build-logic plugin on purpose: applying a build-logic plugin to the
// root project puts the whole plugin jar on the build classpath with an unknown
// version, which then collides with the aliases the modules use ("already on
// the classpath with an unknown version").
//
// Each rule is `module|forbidden-package-prefix|allowed`. `allowed` is a
// ratchet, not a licence: it records debt that a phase is going to remove, and
// the phase that removes the imports must lower the number.

val boundaryRules =
    listOf(
        // :domain is pure Kotlin — no Android, no Drosh module.
        "domain|android|0",
        "domain|androidx|0",
        "domain|dev.drosh.data|0",
        "domain|dev.drosh.terminal|0",
        "domain|dev.drosh.terminal.engine|0",
        "domain|dev.drosh.linux|0",
        "domain|dev.drosh.designsystem|0",
        // :linux is the Linux userland — no UI, no session, no engine.
        "linux|dev.drosh.terminal|0",
        "linux|dev.drosh.terminal.engine|0",
        "linux|dev.drosh.data|0",
        "linux|dev.drosh.designsystem|0",
        "linux|androidx.compose|0",
        // :terminal:engine is the Rust core's Kotlin side; no sessions, guest, data, UI or Compose.
        "terminal/engine|dev.drosh.terminal.session|0",
        "terminal/engine|dev.drosh.linux|0",
        "terminal/engine|dev.drosh.data|0",
        "terminal/engine|dev.drosh.designsystem|0",
        "terminal/engine|dev.drosh.app|0",
        "terminal/engine|androidx.compose|0",
        // :terminal:session owns sessions; it never draws and never touches data or the app.
        "terminal/session|dev.drosh.designsystem|0",
        "terminal/session|dev.drosh.app|0",
        "terminal/session|dev.drosh.data|0",
        "terminal/session|androidx.compose|0",
        // :ui is presentation over domain only.
        "designsystem|dev.drosh.terminal|0",
        "designsystem|dev.drosh.terminal.engine|0",
        "designsystem|dev.drosh.feature.terminal|0",
        // :feature:settings sits on the design system; it never reaches the terminal, guest or app.
        "feature/settings|dev.drosh.terminal|0",
        "feature/settings|dev.drosh.linux|0",
        "feature/settings|dev.drosh.data|0",
        "feature/settings|dev.drosh.app|0",
        "feature/settings|dev.drosh.feature.terminal|0",
        // :feature:onboarding sits on the design system and the guest; no terminal, data or app.
        "feature/onboarding|dev.drosh.terminal|0",
        "feature/onboarding|dev.drosh.data|0",
        "feature/onboarding|dev.drosh.app|0",
        "feature/onboarding|dev.drosh.feature.terminal|0",
        // :feature:terminal owns the terminal screen; it never reaches data or the app.
        "feature/terminal|dev.drosh.data|0",
        "feature/terminal|dev.drosh.app|0",
        // :feature:lock draws the PIN screen; it never reaches terminal, data, linux or app.
        "feature/lock|dev.drosh.terminal|0",
        "feature/lock|dev.drosh.linux|0",
        "feature/lock|dev.drosh.data|0",
        "feature/lock|dev.drosh.app|0",
        "feature/lock|dev.drosh.feature.terminal|0",
        // Known debt — must reach 0. `data -> terminal` clears in P3, `ssh` in P5.
        // It was 22 before the guest moved to its own module: the nine imports of
        // the rootfs, the bootstrap and the archive were part of it.
        "data|dev.drosh.terminal|12",
    )

// Modules the plan expects but that are not in the tree yet. A rule may name
// one of these: the checker then asserts that the module is *still* absent, so
// a rule written for a module that has not been built cannot pass by accident,
// and cannot be forgotten when the module arrives — the checker says so.
//
// :linux is not here any more: the module exists, so its rules are enforced.
val plannedModules = emptyList<String>()

tasks.register("checkModuleBoundaries") {
    group = "verification"
    description = "Fails when a module imports a package its layer forbids."

    val projectRoot = layout.projectDirectory.asFile
    val rules = boundaryRules
    val planned = plannedModules

    doLast {
        val failures = mutableListOf<String>()
        val plannedFound = linkedSetOf<String>()
        var knownDebt = 0

        for (entry in rules) {
            val (module, forbidden, allowedText) = entry.split('|')
            val allowed = allowedText.toInt()
            val sourceDir = File(projectRoot, "$module/src/main")
            if (!sourceDir.isDirectory) {
                if (module in planned) {
                    plannedFound += module
                } else {
                    failures += "$module has no src/main — a boundary rule names a module that is not in the tree."
                }
                continue
            }
            if (module in planned) {
                failures += "$module is in the planned list but exists now — move its rules out of plannedModules."
            }

            val hits = mutableListOf<String>()
            for (file in sourceDir.walkTopDown()) {
                if (!file.isFile) continue
                if (file.extension != "kt" && file.extension != "java") continue

                var lineNumber = 0
                for (line in file.readLines()) {
                    lineNumber++
                    val trimmed = line.trim()
                    if (!trimmed.startsWith("import ")) continue

                    val fqn =
                        trimmed
                            .removePrefix("import ")
                            .removeSuffix(";")
                            .substringBefore(" as ")
                            .trim()
                    if (fqn != forbidden && !fqn.startsWith("$forbidden.")) continue

                    val path = file.relativeTo(projectRoot).invariantSeparatorsPath
                    hits += "  $path:$lineNumber  $fqn"
                }
            }

            knownDebt += allowed
            when {
                hits.size > allowed -> {
                    failures +=
                        buildString {
                            appendLine("$module imports $forbidden ${hits.size} time(s); the boundary allows $allowed.")
                            hits.take(20).forEach { appendLine(it) }
                            if (hits.size > 20) appendLine("  … ${hits.size - 20} more")
                        }
                }

                hits.size < allowed -> {
                    failures += "$module -> $forbidden: ${hits.size} import(s), baseline says $allowed. " +
                        "Lower the baseline in build.gradle.kts."
                }
            }
        }

        if (failures.isNotEmpty()) {
            throw GradleException(
                buildString {
                    appendLine("Module boundary violation — see docs/ARCHITECTURE.md §3.")
                    appendLine()
                    failures.forEach { appendLine(it.trimEnd()) }
                },
            )
        }

        val summary =
            "module boundaries: ${rules.size} rules enforced, $knownDebt known debt import(s)" +
                if (plannedFound.isEmpty()) "" else ", ${plannedFound.size} planned module(s) not built yet: ${plannedFound.joinToString()}"
        logger.lifecycle(summary)
    }
}

// Every module's `check` runs the boundary task, so `./gradlew check` is the
// whole gate and nobody has to remember a second command.
subprojects {
    tasks.matching { it.name == "check" }.configureEach {
        dependsOn(":checkModuleBoundaries")
    }
}
