pluginManagement {
    includeBuild("build-logic")

    repositories {
        maven("https://maven.fabricmc.net/") {
            name = "Fabric"
        }
        maven("https://maven4.bai.lol")
        maven("https://maven.casualchampionships.net/snapshots") {
            name = "CasualChampionships"
            content { includeGroupAndSubgroups("net.casualchampionships") }
        }
        mavenCentral()
        gradlePluginPortal()
    }
}
