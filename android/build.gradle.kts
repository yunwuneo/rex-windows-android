buildscript {
    repositories { google(); mavenCentral() }
    dependencies {
        // Gradle 8.9 pins AGP 8.7. Use a Kotlin 2.3-aware dexer for the mpv AAR.
        classpath("com.android.tools:r8:8.13.19")
    }
}

plugins {
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.android.library) apply false
    alias(libs.plugins.kotlin.android) apply false
    alias(libs.plugins.kotlin.compose) apply false
    alias(libs.plugins.kotlin.serialization) apply false
}
