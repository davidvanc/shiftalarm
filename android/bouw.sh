#!/usr/bin/env bash
# Bouwt Shiftalarm voor Android, vanuit Git Bash op de pc.
#
#   bash android/bouw.sh                 testversie (be.dhaeyer.shiftalarm.debug), eigen versie
#   bash android/bouw.sh release         ondertekend: de eigen versie als APK (met Deel deze
#                                        app, Nederlands) en de Play Store-versie als bundel
#                                        (.aab, Engels, zonder delen)
#   bash android/bouw.sh <...> installeer  daarna de eigen versie op de gsm zetten
#
# Het Rust-deel wordt op VM 110 gebouwd: op de pc blokkeert Smart App Control de
# Rust-compiler. Gradle (Java) werkt wel op de pc.
#
# De sleutel voor de Play Store is android/shiftalarm-release.jks (niet in git). Het
# wachtwoord is dat van Proton Pass-item "Tolk release keystore" (vault claude-vm) en
# wordt hier opgehaald, nooit bewaard.
set -euo pipefail

soort="${1:-debug}"
installeer="${2:-}"
[[ "$soort" == "installeer" ]] && { soort=debug; installeer=installeer; }

hier="$(cd "$(dirname "$0")" && pwd)"
project="$(dirname "$hier")"
vm=(ssh -F "$HOME/.ssh/codex-ssh.conf" codex-vm110)
so="$hier/app/src/main/jniLibs/arm64-v8a/libshiftalarm.so"

echo "== Rust-deel bouwen op VM 110"
(cd "$project" && tar -cf - Cargo.toml Cargo.lock src android/bouw-rust.sh) | "${vm[@]}" \
    "sudo -u david -H bash -lc 'rm -rf ~/build/shiftalarm && mkdir -p ~/build/shiftalarm && tar -C ~/build/shiftalarm -xf - && bash ~/build/shiftalarm/android/bouw-rust.sh ~/build/shiftalarm'" \
    | grep -vE '^ +(Compiling|Downloaded|Downloading)' || true
mkdir -p "$(dirname "$so")"
"${vm[@]}" "sudo cat /home/david/build/shiftalarm/libshiftalarm.so" > "$so"
[[ -s "$so" ]] || { echo "Geen libshiftalarm.so gekregen." >&2; exit 1; }

export JAVA_HOME="$(ls -d "/c/Program Files/Eclipse Adoptium"/jdk-17* | tail -1)"
export ANDROID_HOME="C:/Android/sdk"

cd "$hier"
if [[ "$soort" == "release" ]]; then
    echo "== Wachtwoord van de sleutel uit Proton Pass"
    wachtwoord="$("${vm[@]}" "sudo -u david -H bash -lc 'pass-login >/dev/null 2>&1; pass-cli item view --item-title \"Tolk release keystore\" --vault-name claude-vm --field password'")"
    [[ -n "$wachtwoord" ]] || { echo "Geen wachtwoord gekregen." >&2; exit 1; }
    export SHIFTALARM_KEYSTORE_FILE=shiftalarm-release.jks
    export SHIFTALARM_KEYSTORE_PASSWORD="$wachtwoord" SHIFTALARM_KEY_PASSWORD="$wachtwoord"
    if [[ ! -f shiftalarm-release.jks ]]; then
        echo "== Nieuwe sleutel shiftalarm-release.jks"
        "$JAVA_HOME/bin/keytool" -genkeypair -keystore shiftalarm-release.jks -alias shiftalarm \
            -keyalg RSA -keysize 4096 -validity 10000 -dname "CN=Shiftalarm, C=BE" \
            -storepass:env SHIFTALARM_KEYSTORE_PASSWORD -keypass:env SHIFTALARM_KEY_PASSWORD
    fi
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
