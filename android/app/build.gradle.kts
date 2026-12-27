import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

val signing = Properties().apply {
    val file = rootProject.file("keystore.properties")
    if (file.exists()) file.inputStream().use { load(it) }
}

android {
    namespace = "app.featherclip"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }

    defaultConfig {
        applicationId = "app.featherclip"
        minSdk = 31
        // 36, not 37: targeting 37 makes Android 17 hold back text messages with a one-time
        // code for hours (FILTER_GENERIC_OTP), which breaks Settings › Copy one-time codes.
        targetSdk = 36
        versionCode = 904
        versionName = "0.9.4"
        ndk { abiFilters += "arm64-v8a" }
    }

    signingConfigs {
        create("release") {
            storeFile = signing.getProperty("storeFile")?.let { rootProject.file(it) }
            storePassword = signing.getProperty("storePassword")
            keyAlias = signing.getProperty("keyAlias")
            keyPassword = signing.getProperty("keyPassword")
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.getByName("release")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_21
        targetCompatibility = JavaVersion.VERSION_21
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    packaging {
        jniLibs { useLegacyPackaging = false }
    }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom-alpha:2026.12.01")
    implementation(composeBom)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.14.0-alpha03")
    implementation("androidx.core:core-ktx:1.20.0")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.12.0-rc01")
    implementation("androidx.camera:camera-camera2:1.8.0-alpha01")
    implementation("androidx.camera:camera-lifecycle:1.8.0-alpha01")
    implementation("androidx.camera:camera-view:1.8.0-alpha01")
    implementation("com.google.zxing:core:3.6.0")
    implementation("cz.adaptech.tesseract4android:tesseract4android:4.9.0")
}
