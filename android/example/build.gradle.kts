// A minimal app around Muxview's agent screens: add a host, trust its key,
// open an agent. It reaches hosts over SSH with :muxview-agent-ssh.
plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

android {
    namespace = "app.local1st.muxview.example"
    compileSdk = 37
    compileSdkMinor = 2

    defaultConfig {
        applicationId = "app.local1st.muxview.example"
        minSdk = 26
        targetSdk = 37
        // CI numbers its builds, so each APK installs over the one before.
        val build = (findProperty("buildNumber") as String?)?.toInt()
        versionCode = build ?: 1
        versionName = if (build != null) "0.1.$build" else "0.1"
        // The ABIs the Rust core is built for; JNA also brings armeabi and MIPS copies.
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a", "x86", "x86_64") }
    }

    // The published APK is signed with Muxview's own key, which CI passes in; without
    // it a release build stays unsigned.
    val keystore = System.getenv("MUXVIEW_KEYSTORE")
    if (keystore != null) {
        signingConfigs {
            create("release") {
                storeFile = file(keystore)
                storePassword = System.getenv("MUXVIEW_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("MUXVIEW_KEY_ALIAS") ?: "muxview"
                keyPassword = System.getenv("MUXVIEW_KEYSTORE_PASSWORD")
            }
        }
        buildTypes.getByName("release").signingConfig = signingConfigs.getByName("release")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
    }

    packaging {
        resources.excludes += setOf("META-INF/versions/9/OSGI-INF/MANIFEST.MF", "META-INF/BCKEY.DSA", "META-INF/BCKEY.SF")
    }
}

dependencies {
    implementation(project(":muxview-agent-ui"))
    implementation(project(":muxview-agent-ssh"))
    // sshj pulls an older bcpkix; keep the three BouncyCastle parts on one release.
    implementation(libs.bouncycastle.bcprov)
    implementation(libs.bouncycastle.bcutil)
    implementation(libs.bouncycastle.bcpkix)

    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.kotlinx.coroutines.android)
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.material3)
    implementation(libs.compose.icons.extended)
}
