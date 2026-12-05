// Muxview's agent screens for Android, in Compose: an agent's sessions, a
// session as a conversation that follows the agent live, and Setup. The app
// around them hands in an AgentRemote and an AgentAppHost; see AgentApp.
plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.kotlin.compose)
}

android {
    namespace = "app.local1st.muxview.ui"
    compileSdk = 37

    defaultConfig {
        minSdk = 26
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
    }
}

dependencies {
    api(project(":muxview-agent-core"))

    implementation(libs.androidx.core.ktx)
    implementation(libs.kotlinx.coroutines.android)
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.material3)
    implementation(libs.compose.icons.extended)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.activity.compose)
    // Blur of the content passing under the floating bars (Apache-2.0, no permissions).
    implementation(libs.haze.blur)

    testImplementation("junit:junit:4.13.2")
}
