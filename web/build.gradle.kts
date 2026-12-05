// Muxview's web client: a small Ktor server that reaches the agents' hosts
// over SSH through the agent core, and serves the page in ui/.
plugins {
    alias(libs.plugins.kotlin.jvm)
    application
}

val ktor = "3.6.2"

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
    implementation(project(":muxview-agent-core"))
    implementation(project(":muxview-agent-ssh"))
    implementation("io.ktor:ktor-server-core:$ktor")
    implementation("io.ktor:ktor-server-cio:$ktor")
    runtimeOnly("org.slf4j:slf4j-simple:2.0.17")
    testImplementation("io.ktor:ktor-server-test-host:$ktor")
    testImplementation("junit:junit:4.13.2")
}

application {
    mainClass.set("app.local1st.muxview.web.MainKt")
    applicationName = "muxview-web"
}

// The page, once built (cd ui && npm ci && npm run build), is served from
// the jar.
tasks.processResources {
    from("ui/dist") { into("static") }
}
