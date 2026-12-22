plugins {
    alias(libs.plugins.dev.drosh.android.library)
}

android {
    namespace = "dev.drosh.terminal.engine"
    defaultConfig {
        minSdk = 26
        ndk {
            abiFilters += setOf("arm64-v8a")
        }
    }

    packaging {
        jniLibs {
            keepDebugSymbols += "**/libghostty-vt.so"
            keepDebugSymbols += "**/libdrosh.so"
        }
    }
}

dependencies {
    api(project(":domain"))
    implementation(libs.androidx.core.ktx)
    implementation(libs.kotlinx.coroutines.android)

    testImplementation(libs.junit)
}
