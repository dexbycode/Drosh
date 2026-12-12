// app/ — Android entry point.
// Per AGENT.md §109: Hilt, Navigation, MainActivity live here.
// Per AGENT.md §112-135: app may depend on ui, data, agent, terminal, ssh,
//                        but never contains business logic itself.

import java.util.Properties

plugins {
    alias(libs.plugins.dev.drosh.android.application)
    alias(libs.plugins.dev.drosh.android.compose)
    alias(libs.plugins.dev.drosh.android.hilt)
    alias(libs.plugins.kotlin.serialization)
}

// Load signing config from keystore.properties (root of repo) if it exists.
// This file is gitignored for production; for Drosh we keep a stable
// debug signing key checked into git (see .gitignore and keystore.properties)
// so that CI-built APKs and locally-built APKs share a signing identity and
// can be installed over each other without uninstalling.
//
// A machine without the file falls back to the committed debug keystore
// below (see `debug-keystore` in signingConfigs). That fallback matters:
// signing with the default per-machine debug key instead made every CI APK
// a different signature, so Android refused each update over the previous
// one with a package parse error (INSTALL_PARSE_FAILED_INCONSISTENT_CERTIFICATES)
// on the device — with the version numbers looking innocent the whole time.
val keystoreProperties =
    Properties().apply {
        val f = rootProject.file("keystore.properties")
        if (f.exists()) {
            f.inputStream().use { load(it) }
        }
    }

// Release signing comes from the environment (CI secrets), never from a
// committed file. KEYSTORE_PATH is resolved against the root project, so
// `app/keystore.jks` in CI means android/app/keystore.jks; an absolute path
// passes through unchanged. All four must be present — a partially
// configured release key is not a configuration. `providers.environmentVariable`
// rather than `System.getenv`, so the configuration cache records these as
// inputs instead of baking in whatever the first run happened to see.
val releaseKeystorePath = providers.environmentVariable("KEYSTORE_PATH").orNull?.takeIf { it.isNotBlank() }
val releaseStorePassword = providers.environmentVariable("KEYSTORE_PASSWORD").orNull?.takeIf { it.isNotBlank() }
val releaseKeyAlias = providers.environmentVariable("KEY_ALIAS").orNull?.takeIf { it.isNotBlank() }
val releaseKeyPassword = providers.environmentVariable("KEY_PASSWORD").orNull?.takeIf { it.isNotBlank() }
val isReleaseSigningConfigured =
    releaseKeystorePath != null &&
        releaseStorePassword != null &&
        releaseKeyAlias != null &&
        releaseKeyPassword != null

android {
    namespace = "dev.drosh"

    defaultConfig {
        applicationId = "dev.drosh"
        // Version code / name sourced from build config injected by convention plugin.
        targetSdk = 28

        // AndroidJUnitRunner is configured by the convention plugin.
    }

    signingConfigs {
        // The committed debug key (keystore.properties / debug-keystore):
        // debug builds only, so CI-built and locally-built debug APKs share
        // one signing identity and install over each other.
        //
        // The keystore and its well-known debug passwords are committed on
        // purpose (android/keystore/debug.keystore) precisely so that no
        // machine needs a local keystore.properties: a checkout without
        // that file used to fall back to Gradle's own per-machine debug key,
        // and every CI build then shipped a different signature, which
        // Android rejects over an existing install of the same app.
        create("debug-keystore") {
            val committed = rootProject.file("keystore/debug.keystore")
            if (keystoreProperties.isNotEmpty()) {
                storeFile = rootProject.file(keystoreProperties.getProperty("storeFile"))
                storePassword = keystoreProperties.getProperty("storePassword")
                keyAlias = keystoreProperties.getProperty("keyAlias")
                keyPassword = keystoreProperties.getProperty("keyPassword")
            } else if (committed.exists()) {
                storeFile = committed
                storePassword = "android"
                keyAlias = "androiddebugkey"
                keyPassword = "android"
            }
            enableV1Signing = true
            enableV2Signing = true
        }
        // The real release key, from the environment. Deliberately separate
        // from the debug config above: a release build must never silently
        // fall back to signing with the committed debug key.
        if (releaseKeystorePath != null &&
            releaseStorePassword != null &&
            releaseKeyAlias != null &&
            releaseKeyPassword != null
        ) {
            create("release") {
                storeFile = rootProject.file(releaseKeystorePath)
                storePassword = releaseStorePassword
                keyAlias = releaseKeyAlias
                keyPassword = releaseKeyPassword
                enableV1Signing = true
                enableV2Signing = true
            }
        }
    }

    buildFeatures {
        buildConfig = true
    }

    defaultConfig {
        // The commit this build was made from, so the About screen can name
        // the exact code rather than a version that covers many commits. A
        // shallow checkout or a missing git answers "unknown" — a build that
        // cannot say where it came from is still a build.
        buildConfigField("String", "GIT_SHA", "\"$gitShortSha\"")
    }

    compileOptions {
        // Required by :editor, which depends on sora-editor's TextMate module:
        // it uses java.time APIs that do not exist below API 33, and this app
        // supports API 26. Must stay in step with :editor's version.
        isCoreLibraryDesugaringEnabled = true
    }

    buildTypes {
        // Debug stays unshrunk: readable stack traces, fast iteration, and the
        // compose tooling, which reaches for classes by name.
        getByName("debug") {
            // Always the shared debug key, never the per-machine default:
            // the default differs on every runner, so CI APKs would not
            // install over each other (`package was not parsed` on update).
            if (keystoreProperties.isNotEmpty() || rootProject.file("keystore/debug.keystore").exists()) {
                signingConfig = signingConfigs.getByName("debug-keystore")
            }
            isMinifyEnabled = false
            isShrinkResources = false
        }
        getByName("release") {
            // The release key from the environment, when configured. When it
            // is not, no signing config is attached here and the task-graph
            // check below refuses assembleRelease/bundleRelease outright —
            // an unsigned or debug-signed "release" must fail the build,
            // not ship. Debug and other local builds are unaffected.
            if (isReleaseSigningConfigured) {
                signingConfig = signingConfigs.getByName("release")
            }
            // Release ships what ships: shrinking on. This is a real change in
            // what reaches the device — R8 rewrites, so anything reached by
            // name at runtime has to survive the rules in proguard-rules.pro.
            // Debug stays unshrunk on purpose, which is why the release
            // workflow is dispatched against this branch before it merges:
            // a shrinking break shows up as a failed release build, not as a
            // crash nobody can reproduce on a debug build.
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
        }
    }

    lint {
        disable += setOf("ExpiredTargetSdkVersion")
    }

    packaging {
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
            // Comprehensiveness for native libs included from terminal module.
            // No termux .so — engine uses Rust core only.
        }
    }

    // Per-ABI APK splits — we ship arm64-v8a only for v1.0 to keep CI artifact
    // count and the APK download size tight. About 99%+ of today's Android
    // devices are arm64 (Pixel / Samsung / OnePlus / Xiaomi / etc.); x86_64 and
    // armeabi-v7a may be added later without changing the workflow — the
    // `include(...)` set is the source of truth.
    //
    // Output artifact produced by `assembleRelease`:
    //   app-arm64-v8a-release-unsigned.apk
    // (No universal APK is created.)
    splits {
        abi {
            isEnable = true
            reset()
            include("arm64-v8a")
            isUniversalApk = false
        }
    }
}

// Fail closed on release builds. The check runs on the task graph, against
// the tasks actually requested, so it covers assembleRelease and
// bundleRelease (including per-ABI variants such as assembleArm64Release)
// without touching anything else: unit tests, lint and assembleDebug keep
// working on a machine with no release secrets at all. A release task
// requested without KEYSTORE_PATH / KEYSTORE_PASSWORD / KEY_ALIAS /
// KEY_PASSWORD set is an error here, with the missing names, instead of an
// APK that silently ships unsigned or signed with the committed debug key.
gradle.taskGraph.whenReady {
    if (!isReleaseSigningConfigured) {
        val requestedReleaseBuild =
            allTasks.any { task ->
                val simpleName = task.path.substringAfterLast(":").lowercase()
                task.path.startsWith(":app:") &&
                    (simpleName.startsWith("assemble") || simpleName.startsWith("bundle")) &&
                    simpleName.endsWith("release")
            }
        if (requestedReleaseBuild) {
            throw org.gradle.api.GradleException(
                "Release signing is not configured: set KEYSTORE_PATH, KEYSTORE_PASSWORD, " +
                    "KEY_ALIAS and KEY_PASSWORD (see the release signingConfig in app/build.gradle.kts). " +
                    "Refusing to assemble a release build. Debug builds are unaffected.",
            )
        }
    }
}

dependencies {
    // Must match :editor's coordinate — see the compileOptions comment there.
    coreLibraryDesugaring(libs.desugar.jdk.libs)

    // Module dependencies — see AGENT.md data flow diagram (§149-163).
    implementation(project(":core"))
    // The engine rides in every debug APK from R1 on; its .so is asserted in
    // CI so a missing cross-build fails here, not on the device.
    implementation(project(":domain"))
    implementation(project(":data"))
    implementation(project(":features:agent"))
    implementation(project(":features:terminal"))
    implementation(project(":terminal"))
    implementation(project(":linux"))
    implementation(project(":features:ssh"))
    implementation(project(":ui"))
    implementation(project(":theme"))
    implementation(project(":features:editor"))
    implementation(libs.androidx.datastore.preferences)

    // AndroidX entry-point
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.appcompat)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.core.splashscreen)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.lifecycle.runtime.ktx)
    implementation(libs.androidx.lifecycle.service)
    implementation(libs.androidx.navigation.compose)

    implementation(libs.hilt.navigation.compose)
    implementation(libs.hilt.lifecycle.viewmodel.compose)

    // WorkManager — cron / agent watch scheduled background work.
    implementation(libs.androidx.work.runtime.ktx)

    // Splash screen + exported launcher theme (Material You launch).
    debugImplementation(libs.compose.ui.tooling)

    // Unit / instrumented tests
    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)
    testImplementation(libs.turbine)
    testImplementation(libs.robolectric)
    testImplementation(libs.mockk)
    androidTestImplementation(libs.androidx.test.ext.junit)
    androidTestImplementation(libs.androidx.test.espresso.core)
    androidTestImplementation(libs.androidx.test.core)
    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.kotlinx.coroutines.test)
    androidTestImplementation(libs.turbine)
    androidTestImplementation(libs.mockk.android)
    androidTestImplementation(libs.hilt.android.testing)
    androidTestImplementation(libs.compose.ui.test.junit4)
    debugImplementation(libs.compose.ui.test.manifest)
}

/**
 * The commit this build was made from.
 *
 * `providers.exec` rather than a bare `ProcessBuilder`: the configuration
 * cache records the command as an input, so this is a tracked, cached
 * lookup rather than an untracked process at configuration time. Anything
 * that goes wrong — no git, a shallow checkout — answers "unknown"; a build
 * that cannot say where it came from is still a build.
 */
val gitShortSha: String =
    providers
        .exec {
            commandLine("git", "rev-parse", "--short", "HEAD")
            workingDir = rootDir
        }.standardOutput.asText
        .map { it.trim() }
        .getOrElse("unknown")
