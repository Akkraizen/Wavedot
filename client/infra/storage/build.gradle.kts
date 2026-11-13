plugins {
    id("wavedot.kmp.library")
}

kotlin {
    sourceSets {
        commonMain.dependencies {
            api(projects.client.core.common)
            api(projects.client.core.domain)
        }
        jvmMain.dependencies {
            implementation(libs.jna.platform)
        }
    }
}
