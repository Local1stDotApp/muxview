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
        versionCode = 1
        versionName = "0.1"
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
