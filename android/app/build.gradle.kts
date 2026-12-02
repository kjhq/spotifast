// The Android shell around the Rust app. `android/build.sh` builds
// libspotifast.so with cargo into src/main/jniLibs first; this packages it
// with GameActivity, which loads it and calls `android_main`.
plugins {
    id("com.android.application")
}

android {
    namespace = "dev.kjhq.spotifast"
    compileSdk = 35
    // NDK 28+ builds and ships 16 KB-aligned libraries, which Android 15+ phones expect.
    ndkVersion = "30.0.16248370"

    defaultConfig {
        applicationId = "dev.kjhq.spotifast"
        minSdk = 31
        targetSdk = 35
        versionCode = 1
        versionName = "0.1"
        ndk {
            // `-Pabis=arm64-v8a,x86_64` adds the emulator's; phones need arm64 alone.
            abiFilters += ((project.findProperty("abis") as String?) ?: "arm64-v8a").split(",")
        }
    }

    buildTypes {
        getByName("debug") {
            // The .so is built optimised by cargo; Gradle only packages it.
            isJniDebuggable = false
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    packaging {
        jniLibs {
            // Keep libspotifast.so's symbols as cargo left them.
            keepDebugSymbols += "**/*.so"
        }
    }
}

dependencies {
    // One Kotlin standard library: appcompat and games-activity pull different ones.
    implementation(platform("org.jetbrains.kotlin:kotlin-bom:1.8.22"))
    // android-activity 0.6 is written against GameActivity 4.4.0.
    implementation("androidx.games:games-activity:4.4.0")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("androidx.core:core:1.13.1")
}
