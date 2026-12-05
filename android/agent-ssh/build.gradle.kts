// An AgentHost over SSH with sshj: one connection carries every command and
// file the agent core asks for. Plain Kotlin on the JVM, for any client that
// has no SSH of its own: the web server and the Android example use it.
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
    api(project(":muxview-agent-core"))
    api(libs.sshj)
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.apache.sshd:sshd-core:2.14.0")
    testRuntimeOnly("org.slf4j:slf4j-simple:2.0.17")
}
