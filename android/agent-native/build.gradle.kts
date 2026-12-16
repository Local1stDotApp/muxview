// The Rust core (ffi/ at the repository's root) for Android: libmuxview_ffi.so
// for each ABI, built with cargo and the NDK's clang, and JNA, through which
// agent-core's generated bindings (app.local1st.muxview.ffi) call it.
import java.io.File
import javax.inject.Inject

plugins {
    alias(libs.plugins.android.library)
}

android {
    namespace = "app.local1st.muxview.rust"
    compileSdk = 37
    compileSdkMinor = 2
    ndkVersion = "29.0.14206865"
    defaultConfig {
        minSdk = 26
        consumerProguardFiles("consumer-rules.pro")
    }
}

dependencies {
    api("net.java.dev.jna:jna:5.19.1@aar")
}

/** Builds the core for each Android ABI into [outputDir]/<abi>/libmuxview_ffi.so. */
abstract class CargoAndroidBuild @Inject constructor(private val exec: ExecOperations) : DefaultTask() {
    @get:InputFiles
    @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val sources: ConfigurableFileCollection

    @get:Internal
    abstract val workspace: DirectoryProperty

    @get:Internal
    abstract val ndkDir: DirectoryProperty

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
        // One prebuilt toolchain per NDK: darwin-x86_64, linux-x86_64 or windows-x86_64.
        val toolchain = ndkDir.get().asFile.resolve("toolchains/llvm/prebuilt").listFiles()!!.first { it.isDirectory }
        val bin = toolchain.resolve("bin")
        val target = targetDir.get().asFile
        for ((abi, triple, clang) in ABIS) {
            val upper = triple.uppercase().replace('-', '_')
            val lower = triple.replace('-', '_')
            exec.exec {
                workingDir = workspace.get().asFile
                commandLine(rustTool("rustup"), "target", "add", triple)
            }
            exec.exec {
                workingDir = workspace.get().asFile
                environment("CARGO_TARGET_DIR", target.path)
                environment("CARGO_TARGET_${upper}_LINKER", bin.resolve("${clang}$MIN_SDK-clang").path)
                environment("CC_$lower", bin.resolve("${clang}$MIN_SDK-clang").path)
                environment("AR_$lower", bin.resolve("llvm-ar").path)
                // `rustc --crate-type`: cargo leaves out the profile's LTO
                // where it also builds the crate as a Rust library, as
                // ffi/Cargo.toml asks. Android reads packed relocations
                // since version 6; unpacked they are a tenth of the file.
                commandLine(
                    rustTool("cargo"), "rustc", "--quiet", "--locked", "-p", "muxview-ffi", "--lib",
                    "--crate-type", "cdylib", "--profile", "ffi", "--target", triple,
                    "--", "-C", "link-arg=-Wl,--pack-dyn-relocs=android",
                )
            }
            val library = target.resolve("$triple/ffi/libmuxview_ffi.so")
            library.copyTo(outputDir.get().asFile.resolve("$abi/libmuxview_ffi.so"), overwrite = true)
        }
    }

    private companion object {
        const val MIN_SDK = 26
        val ABIS = listOf(
            Triple("arm64-v8a", "aarch64-linux-android", "aarch64-linux-android"),
            Triple("armeabi-v7a", "armv7-linux-androideabi", "armv7a-linux-androideabi"),
            Triple("x86", "i686-linux-android", "i686-linux-android"),
            Triple("x86_64", "x86_64-linux-android", "x86_64-linux-android"),
        )
    }
}

// The repository's root holds the cargo workspace. CARGO_TARGET_DIR keeps
// cargo's work out of the checkout (CI wipes it); else it stays in build/.
val workspaceDir: Directory = layout.projectDirectory.dir("../..")
val cargoBuild = tasks.register<CargoAndroidBuild>("cargoAndroidBuild") {
    workspace.set(workspaceDir)
    sources.from(
        workspaceDir.files("Cargo.toml", "Cargo.lock", "core/Cargo.toml", "ffi/Cargo.toml"),
        workspaceDir.dir("core/src"),
        workspaceDir.dir("ffi/src"),
    )
    ndkDir.set(androidComponents.sdkComponents.ndkDirectory)
    targetDir.set(
        System.getenv("CARGO_TARGET_DIR")?.takeIf { it.isNotBlank() }?.let { layout.projectDirectory.dir(it) }
            ?: layout.buildDirectory.dir("cargo").get(),
    )
    outputDir.set(layout.buildDirectory.dir("jniLibs"))
}

androidComponents {
    onVariants { variant ->
        variant.sources.jniLibs?.addGeneratedSourceDirectory(cargoBuild, CargoAndroidBuild::outputDir)
    }
}
