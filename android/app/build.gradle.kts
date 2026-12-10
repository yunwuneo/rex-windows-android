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

val localUpdateProps = Properties().apply {
    val file = rootProject.file("local.properties")
    if (file.isFile) file.inputStream().use { load(it) }
}

fun updateProperty(env: String, property: String): String =
    (providers.environmentVariable(env).orNull ?: localUpdateProps.getProperty(property)).orEmpty().trim()

fun javaStringLiteral(value: String): String = buildString {
    append('"')
    for (char in value) {
        append(when (char) {
            '"' -> "\\\""
            '\\' -> "\\\\"
            '\n' -> "\\n"
            '\r' -> "\\r"
            '\t' -> "\\t"
            '\b' -> "\\b"
            '\u000C' -> "\\f"
            else -> if (char.isISOControl()) "\\" + char.code.toString(8).padStart(3, '0') else char.toString()
        })
    }
    append('"')
}

android {
    namespace = "com.rex.android"
    compileSdk = 36
    ndkVersion = "27.2.12479018"

    defaultConfig {
        applicationId = "com.rex.android"
        minSdk = 26
        targetSdk = 35
        versionCode = 2
        versionName = "0.1.1"
        buildConfigField("String", "UPDATE_TOKEN", javaStringLiteral(updateProperty("TEAM_UPDATE_TOKEN", "team.update.token")))
        val channel = updateProperty("REX_UPDATE_CHANNEL", "rex.update.channel")
        buildConfigField("String", "UPDATE_CHANNEL", javaStringLiteral(if (channel.equals("stable", true)) "stable" else "beta"))
        val owner = updateProperty("REX_UPDATE_OWNER", "rex.update.owner").ifEmpty { "admin" }
        buildConfigField("String", "UPDATE_OWNER", javaStringLiteral(owner))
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
            buildConfigField("String", "UPDATE_PLATFORM", "\"android\"")
        }
        create("tv") {
            dimension = "formFactor"
            applicationId = "com.rex.android.tv"
            buildConfigField("String", "UPDATE_PLATFORM", "\"android-tv\"")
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
    buildFeatures {
        compose = true
        buildConfig = true
    }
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
    testImplementation(libs.junit)
}

tasks.matching { it.name == "testMobileDebugUnitTest" || it.name == "testTvDebugUnitTest" }.configureEach {
    dependsOn(":core:model:testDebugUnitTest", ":core:native:testDebugUnitTest",
        ":core:network:testDebugUnitTest", ":core:player:testDebugUnitTest", ":feature:shared:testDebugUnitTest")
    if (name == "testMobileDebugUnitTest") dependsOn(":feature:mobile:testDebugUnitTest")
    if (name == "testTvDebugUnitTest") dependsOn(":feature:tv:testDebugUnitTest")
}
