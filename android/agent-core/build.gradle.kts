// Muxview's agent core: finds the agents on a server, reads their logs and
// drives them through Herdr, in plain Kotlin on the JVM. No Android, no UI and
// no network library: a client reaches its servers through AgentHost. Part of
// it is the Rust core (ffi/ at the repository's root), which the generated
// bindings in app.local1st.muxview.ffi call through JNA.
import java.io.File
import javax.inject.Inject

plugins {
    alias(libs.plugins.kotlin.jvm)
    `java-test-fixtures`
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
    // An Android app gets JNA and the core's library from agent-native.
    compileOnly("net.java.dev.jna:jna:5.19.1")
    testFixturesApi("net.java.dev.jna:jna:5.19.1")
    testImplementation("junit:junit:4.13.2")
}

/**
 * Builds the Rust core for this computer into [outputDir], under the folder
 * JNA looks in on the class path (darwin-aarch64, linux-x86-64, ...).
 */
abstract class CargoHostBuild @Inject constructor(private val exec: ExecOperations) : DefaultTask() {
    @get:InputFiles
    @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val sources: ConfigurableFileCollection

    @get:Internal
    abstract val workspace: DirectoryProperty

    @get:Internal
    abstract val targetDir: DirectoryProperty

    @get:OutputDirectory
    abstract val outputDir: DirectoryProperty

    /**
     * A Rust tool (cargo, rustup): from PATH, else rustup's own folder. A
     * Gradle daemon keeps the PATH it started with, which may not have it.
     */
    private fun rustTool(name: String): String =
        (System.getenv("PATH").orEmpty().split(File.pathSeparator) + "${System.getProperty("user.home")}/.cargo/bin")
            .map { File(it, name) }
            .firstOrNull { it.canExecute() }
            ?.path ?: name

    @TaskAction
    fun build() {
        val osName = System.getProperty("os.name")
        val (os, library) = when {
            osName.startsWith("Mac") -> "darwin" to "libmuxview_ffi.dylib"
            osName.startsWith("Windows") -> "win32" to "muxview_ffi.dll"
            else -> "linux" to "libmuxview_ffi.so"
        }
        val arch = when (val name = System.getProperty("os.arch")) {
            "x86_64", "amd64" -> "x86-64"
            else -> name
        }
        val target = targetDir.get().asFile
        exec.exec {
            workingDir = workspace.get().asFile
            environment("CARGO_TARGET_DIR", target.path)
            commandLine(rustTool("cargo"), "build", "--quiet", "--locked", "-p", "muxview-ffi", "--lib")
        }
        val out = outputDir.get().asFile
        out.deleteRecursively()
        target.resolve("debug/$library").copyTo(out.resolve("$os-$arch/$library"))
    }
}

// The repository's root holds the cargo workspace. CARGO_TARGET_DIR keeps
// cargo's work out of the checkout (CI wipes it); else it stays in build/.
val workspaceDir: Directory = layout.projectDirectory.dir("../..")
val cargoHostBuild = tasks.register<CargoHostBuild>("cargoHostBuild") {
    workspace.set(workspaceDir)
    sources.from(
        workspaceDir.files("Cargo.toml", "Cargo.lock", "core/Cargo.toml", "ffi/Cargo.toml"),
        workspaceDir.dir("core/src"),
        workspaceDir.dir("ffi/src"),
    )
    targetDir.set(
        System.getenv("CARGO_TARGET_DIR")?.takeIf { it.isNotBlank() }?.let { layout.projectDirectory.dir(it) }
            ?: layout.buildDirectory.dir("cargo").get(),
    )
    outputDir.set(layout.buildDirectory.dir("rust-host"))
}

// A module whose tests reach the core adds
// testImplementation(testFixtures(project(":muxview-agent-core"))); this
// module's own tests have the fixtures already.
sourceSets.named("testFixtures") {
    resources.srcDir(cargoHostBuild)
}

tasks.withType<Test>().configureEach {
    jvmArgs("--enable-native-access=ALL-UNNAMED")
}
