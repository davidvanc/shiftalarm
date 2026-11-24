import java.io.FileInputStream
import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

// Ondertekening: uit omgevingsvariabelen (bouw-android.ps1 haalt het wachtwoord uit
// Proton Pass) of uit keystore.properties (staat niet in git). Ontbreken beide, dan
// bouwt de release gewoon niet-ondertekend.
val keystoreProperties = Properties().apply {
    val file = rootProject.file("keystore.properties")
    if (file.exists()) FileInputStream(file).use { load(it) }
}

fun signingValue(env: String, property: String): String? =
    System.getenv(env) ?: keystoreProperties.getProperty(property)

android {
    namespace = "be.dhaeyer.shiftalarm"
    compileSdk = 36

    defaultConfig {
        applicationId = "be.dhaeyer.shiftalarm"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "1.0"

        // Het Rust-deel wordt enkel voor arm64 gebouwd: elke gsm van de laatste jaren.
        ndk {
            abiFilters += "arm64-v8a"
        }
    }

    // Twee versies uit dezelfde code. "eigen" is Davids versie, met Deel deze app;
    // "playstore" gaat naar de Play Store en kan geen installatiebestanden doorgeven.
    // Wat alleen in één versie hoort, staat in src/eigen of src/playstore.
    flavorDimensions += "versie"
    productFlavors {
        create("eigen") {
            dimension = "versie"
        }
        create("playstore") {
            dimension = "versie"
        }
    }

    signingConfigs {
        create("release") {
            val store = signingValue("SHIFTALARM_KEYSTORE_FILE", "storeFile")
            if (store != null) {
                storeFile = rootProject.file(store)
                storePassword = signingValue("SHIFTALARM_KEYSTORE_PASSWORD", "storePassword")
                keyAlias = signingValue("SHIFTALARM_KEY_ALIAS", "keyAlias") ?: "shiftalarm"
                keyPassword = signingValue("SHIFTALARM_KEY_PASSWORD", "keyPassword")
            }
        }
    }

    buildTypes {
        debug {
            // Een testversie kan zo naast de echte app op de gsm staan.
            applicationIdSuffix = ".debug"
            versionNameSuffix = "-test"
        }
        release {
            // Klein genoeg zonder inkorten, en Rust roept methodes van MainActivity op
            // bij naam: die mogen niet hernoemd worden.
            isMinifyEnabled = false
            signingConfigs.getByName("release").takeIf { it.storeFile != null }?.let {
                signingConfig = it
            }
        }
    }

    // Alles in één installatiebestand. "Deel deze app" stuurt het geïnstalleerde bestand
    // door, en dat moet de Rust-bibliotheek zelf bevatten, niet in een apart stuk. Voor de
    // Play Store-versie maakt het niets uit: de app is klein.
    bundle {
        abi { enableSplit = false }
        density { enableSplit = false }
        language { enableSplit = false }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.15.0")
}
