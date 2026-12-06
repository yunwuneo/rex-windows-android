import java.util.Properties

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
}

val keystorePropsFile = rootProject.file("keystore.properties")
val keystoreProps = Properties().apply {
    if (keystorePropsFile.isFile) {
        keystorePropsFile.inputStream().use { load(it) }
    }
}
val hasReleaseSigning = keystorePropsFile.isFile &&
    !keystoreProps.getProperty("storeFile").isNullOrBlank() &&
    !keystoreProps.getProperty("storePassword").isNullOrBlank() &&
    !keystoreProps.getProperty("keyAlias").isNullOrBlank() &&
    !keystoreProps.getProperty("keyPassword").isNullOrBlank()

android {
    namespace = "com.rex.android"
    compileSdk = 36
    ndkVersion = "27.2.12479018"

    defaultConfig {
        applicationId = "com.rex.android"
        minSdk = 26
        targetSdk = 35
        versionCode = 1
        versionName = "0.1.0"
    }

    signingConfigs {
        if (hasReleaseSigning) {
            create("release") {
                storeFile = file(keystoreProps.getProperty("storeFile"))
                storePassword = keystoreProps.getProperty("storePassword")
                keyAlias = keystoreProps.getProperty("keyAlias")
                keyPassword = keystoreProps.getProperty("keyPassword")
                enableV1Signing = true
                enableV2Signing = true
                enableV3Signing = true
            }
        }
    }

    flavorDimensions += "formFactor"
    productFlavors {
        create("mobile") {
            dimension = "formFactor"
            applicationId = "com.rex.android"
        }
        create("tv") {
            dimension = "formFactor"
            applicationId = "com.rex.android.tv"
        }
    }

    buildTypes {
        debug { ndk.abiFilters += listOf("arm64-v8a", "x86_64") }
        release {
            // Both APK and bundle require an ABI provided by rex-ffi.
            ndk.abiFilters += "arm64-v8a"
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            if (hasReleaseSigning) {
                signingConfig = signingConfigs.getByName("release")
            }
        }
    }

    packaging {
        jniLibs.useLegacyPackaging = false
        resources.excludes += setOf("META-INF/DEPENDENCIES", "META-INF/INDEX.LIST")
    }
    buildFeatures { compose = true }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
        isCoreLibraryDesugaringEnabled = true
    }
}
kotlin { compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) } }

dependencies {
    implementation(project(":feature:shared"))
    "mobileImplementation"(project(":feature:mobile"))
    "tvImplementation"(project(":feature:tv"))
    implementation(libs.activity.compose)
    coreLibraryDesugaring(libs.desugar)
}

tasks.matching { it.name == "testMobileDebugUnitTest" || it.name == "testTvDebugUnitTest" }.configureEach {
    dependsOn(":core:model:testDebugUnitTest", ":core:native:testDebugUnitTest",
        ":core:network:testDebugUnitTest", ":core:player:testDebugUnitTest", ":feature:shared:testDebugUnitTest")
    if (name == "testMobileDebugUnitTest") dependsOn(":feature:mobile:testDebugUnitTest")
    if (name == "testTvDebugUnitTest") dependsOn(":feature:tv:testDebugUnitTest")
}
