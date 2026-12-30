plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

// A versão é a do Vitral do computador: os dois saem juntos, e o celular sabe que ficou para trás
// comparando os números.
val versao = providers.fileContents(rootProject.layout.projectDirectory.file("../Cargo.toml")).asText.get()
    .lineSequence().first { it.startsWith("version = ") }.substringAfter('"').substringBefore('"')

/** 1.2.3 vira 1002003: o Android só instala por cima um número igual ou maior. */
fun numero(versao: String): Int {
    val (maior, menor, correcao) = versao.substringBefore('-').split('.').map(String::toInt)
    return maior * 1_000_000 + menor * 1_000 + correcao
}

android {
    namespace = "com.victormenegate.vitral"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }

    defaultConfig {
        applicationId = "com.victormenegate.vitral"
        minSdk = 26
        targetSdk = 37
        versionCode = numero(versao)
        versionName = versao
        // Só os processadores para os quais o nucleo.sh compila: uma dependência traz também o x86, e
        // num aparelho desses o app instalaria sem a nossa biblioteca.
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a", "x86_64") }
    }

    // O release sai sem assinatura: quem assina é o celular/assinar.sh, com a chave que fica fora
    // do repositório.
    buildTypes.getByName("release") {
        isMinifyEnabled = true
        isShrinkResources = true
        proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    // As bibliotecas nativas (uma por processador) comprimidas: o arquivo a baixar fica com metade
    // do tamanho, e o Android as abre ao instalar.
    packaging.jniLibs.useLegacyPackaging = true

    testOptions.unitTests {
        isIncludeAndroidResources = true
        all {
            it.maxHeapSize = "2g"
            it.systemProperty("roborazzi.test.record", "true")
            it.systemProperty("robolectric.pixelCopyRenderMode", "hardware")
        }
    }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.core:core-ktx:1.20.0")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.11.1")
    implementation("androidx.work:work-runtime-ktx:2.12.0")
    // As respostas do agente são Markdown.
    implementation("org.commonmark:commonmark:0.33.0")
    implementation("org.commonmark:commonmark-ext-gfm-tables:0.33.0")
    // Lê o QR code sem depender dos serviços do Google.
    implementation("com.journeyapps:zxing-android-embedded:4.3.0")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.robolectric:robolectric:4.18.1")
    testImplementation("io.github.takahirom.roborazzi:roborazzi:1.83.0")
    testImplementation("io.github.takahirom.roborazzi:roborazzi-compose:1.83.0")
    testImplementation(platform("androidx.compose:compose-bom:2026.12.00"))
    testImplementation("androidx.compose.ui:ui-test-junit4")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
}
