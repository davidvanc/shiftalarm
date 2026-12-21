#!/usr/bin/env bash
# Bouwt Shiftalarm voor Android, helemaal op de pc, vanuit Git Bash.
#
#   bash android/bouw.sh                 testversie (be.dhaeyer.shiftalarm.debug), eigen versie
#   bash android/bouw.sh release         ondertekend: de eigen versie als APK (met Deel deze
#                                        app, Nederlands) en de Play Store-versie als bundel
#                                        (.aab, Engels, zonder delen)
#   bash android/bouw.sh <...> installeer  daarna de eigen versie op de gsm zetten
#
# Nodig op de pc: Rust (rustup, target aarch64-linux-android), de Android SDK met een NDK
# in ~/Android/Sdk (of ANDROID_HOME) en JDK 17 van Eclipse Adoptium.
#
# De sleutel voor de Play Store is android/shiftalarm-release.jks (niet in git). Bij een
# release vraagt het script het wachtwoord; je typt het zelf in (Proton Pass-item
# "Tolk release keystore"). Het wordt nergens bewaard.
set -euo pipefail

soort="${1:-debug}"
installeer="${2:-}"
[[ "$soort" == "installeer" ]] && { soort=debug; installeer=installeer; }

hier="$(cd "$(dirname "$0")" && pwd)"

export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
export JAVA_HOME="${JAVA_HOME:-$(ls -d "/c/Program Files/Eclipse Adoptium"/jdk-17* | tail -1)}"

echo "== Rust-deel bouwen"
# Mislukt dit, dan stoppen: anders zou een oude libshiftalarm.so in de app belanden.
bash "$hier/bouw-rust.sh" || { echo "Het Rust-deel bouwde niet." >&2; exit 1; }

cd "$hier"
if [[ "$soort" == "release" ]]; then
    [[ -f shiftalarm-release.jks ]] || { echo "android/shiftalarm-release.jks ontbreekt." >&2; exit 1; }
    read -rs -p "Wachtwoord van de sleutel (Proton Pass: Tolk release keystore): " wachtwoord
    echo
    [[ -n "$wachtwoord" ]] || { echo "Geen wachtwoord ingegeven." >&2; exit 1; }
    export SHIFTALARM_KEYSTORE_FILE=shiftalarm-release.jks
    export SHIFTALARM_KEYSTORE_PASSWORD="$wachtwoord" SHIFTALARM_KEY_PASSWORD="$wachtwoord"
    ./gradlew --console=plain -q :app:assembleEigenRelease :app:bundlePlaystoreRelease
    apk="$hier/app/build/outputs/apk/eigen/release/app-eigen-release.apk"
    echo "Eigen versie (APK):      $apk"
    echo "Play Store-versie (AAB): $hier/app/build/outputs/bundle/playstoreRelease/app-playstore-release.aab"
else
    ./gradlew --console=plain -q :app:assembleEigenDebug
    apk="$hier/app/build/outputs/apk/eigen/debug/app-eigen-debug.apk"
    echo "APK: $apk"
fi

if [[ -n "$installeer" ]]; then
    echo "== Op de gsm zetten"
    "$HOME/platform-tools/adb.exe" install -r "$(cygpath -w "$apk")"
fi
