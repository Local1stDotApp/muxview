pluginManagement {
    repositories {
        gradlePluginPortal()
        mavenCentral()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        mavenCentral()
    }
    versionCatalogs {
        // The agent core's build file reads this catalog, so the web server
        // builds it with the same Kotlin as the phone clients.
        create("libs") {
            from(files("../android/gradle/libs.versions.toml"))
        }
    }
}

rootProject.name = "muxview-web"

include(":muxview-agent-core")
project(":muxview-agent-core").projectDir = file("../android/agent-core")
include(":muxview-agent-ssh")
project(":muxview-agent-ssh").projectDir = file("../android/agent-ssh")
