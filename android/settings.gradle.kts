pluginManagement {
    repositories { google(); mavenCentral(); gradlePluginPortal() }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories { google(); mavenCentral() }
}
rootProject.name = "Rex"
include(":app", ":core:model", ":core:native", ":core:network", ":core:designsystem",
    ":core:player", ":feature:shared", ":feature:mobile", ":feature:tv")
