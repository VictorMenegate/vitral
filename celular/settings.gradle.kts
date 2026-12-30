// MAVEN_ESPELHO: um espelho do Maven Central, posto na frente dele (gradle-ci.sh, quando o Central
// recusa).
pluginManagement {
    repositories {
        google()
        System.getenv("MAVEN_ESPELHO")?.let { maven(it) }
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        System.getenv("MAVEN_ESPELHO")?.let { maven(it) }
        mavenCentral()
    }
}
rootProject.name = "vitral-celular"
include(":app")
