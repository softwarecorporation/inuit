plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

// Copy the example screens and fonts into the app's assets.
val inuitAssets = layout.buildDirectory.dir("generated/inuitAssets")
val screens by tasks.registering(Sync::class) {
    listOf(
        "../../../companion/CompanionScreen.inui",
        "../../../companion/context.json",
        "../../../fonts/Geist[wght].ttf",
        "../../../fonts/GeistMono[wght].ttf",
        "../../shared/PairingScreen.inui",
        "../../shared/pairing.json",
    ).forEach { from(file(it)) }
    into(inuitAssets)
}

android {
    namespace = "software.corporation.inuit.host"
    compileSdk = 35

    defaultConfig {
        applicationId = "software.corporation.inuit.host"
        minSdk = 26
        targetSdk = 35
        versionCode = 1
        versionName = "0.1.0"
        // The library of Inuit is built by scripts/inuit-android.sh for these ABIs.
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a", "x86_64") }
    }

    sourceSets {
        getByName("main") {
            assets.srcDir(inuitAssets)
            // libinuit_android.so for each ABI, as scripts/inuit-android.sh builds it.
            jniLibs.srcDir("../../../../target/inuit-android")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlin { jvmToolchain(17) }
}

tasks.named("preBuild") { dependsOn(screens) }

dependencies {
    implementation("androidx.appcompat:appcompat:1.7.0")
    // The platform instrumentation runner provides the test classes on the device.
    androidTestCompileOnly(files(androidComponents.sdkComponents.sdkDirectory.map {
        it.file("platforms/android-${android.compileSdk}/optional/android.test.base.jar")
    }))
}
