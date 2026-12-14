pluginManagement {
    repositories {
        google {
            content {
                includeGroupByRegex("com\\.android.*")
                includeGroupByRegex("com\\.google.*")
                includeGroupByRegex("androidx.*")
            }
        }
        gradlePluginPortal()
        mavenCentral()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
}

rootProject.name = "muxview"

// The same project names an app that builds Muxview inside its own Gradle
// build gives them (XFiles does), so each module's build file reads the same
// in both.
include(":muxview-agent-core")
project(":muxview-agent-core").projectDir = file("agent-core")
include(":muxview-agent-native")
project(":muxview-agent-native").projectDir = file("agent-native")
include(":muxview-agent-ui")
project(":muxview-agent-ui").projectDir = file("agent-ui")
include(":muxview-agent-ssh")
project(":muxview-agent-ssh").projectDir = file("agent-ssh")

// The example app: Muxview's own build only.
include(":muxview-example")
project(":muxview-example").projectDir = file("example")
