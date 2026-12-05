// Muxview's agent core: finds the agents on a server, reads their logs and
// drives them through Herdr, in plain Kotlin on the JVM. No Android, no UI and
// no network library: a client reaches its servers through AgentHost.
plugins {
    alias(libs.plugins.kotlin.jvm)
}

java {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
    }
}

dependencies {
    testImplementation("junit:junit:4.13.2")
}
