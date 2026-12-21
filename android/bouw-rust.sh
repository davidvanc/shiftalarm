#!/usr/bin/env bash
# Bouwt libshiftalarm.so (het Rust-deel) voor Android (arm64) met de NDK, op de pc zelf.
# Werkt in Git Bash op Windows en ook op Linux. bouw.sh roept dit op.
#
#   bash android/bouw-rust.sh          schrijft android/app/src/main/jniLibs/arm64-v8a/libshiftalarm.so
#
# Nodig: rustup met target aarch64-linux-android (rustup target add aarch64-linux-android)
# en een NDK in de Android SDK (sdk/ndk/<versie>). Een andere plaats kan met ANDROID_NDK_ROOT.
set -euo pipefail

hier="$(cd "$(dirname "$0")" && pwd)"
project="$(dirname "$hier")"
sdk="${ANDROID_HOME:-$HOME/Android/Sdk}"

# De nieuwste NDK in de SDK, tenzij ANDROID_NDK_ROOT iets anders zegt.
ndk="${ANDROID_NDK_ROOT:-$(ls -d "$sdk"/ndk/* 2>/dev/null | sort -V | tail -1)}"
[[ -d "$ndk" ]] || { echo "Geen NDK gevonden in $sdk/ndk." >&2; exit 1; }

# De NDK heeft per besturingssysteem een eigen map met compilers.
if [[ -d "$ndk/toolchains/llvm/prebuilt/windows-x86_64" ]]; then
    bin="$ndk/toolchains/llvm/prebuilt/windows-x86_64/bin"
    cmd=".cmd"
else
    bin="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
    cmd=""
fi

# 26 = minSdk, zoals in app/build.gradle.kts.
clang="$bin/aarch64-linux-android26-clang$cmd"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$clang"
export CC_aarch64_linux_android="$clang"
export AR_aarch64_linux_android="$bin/llvm-ar"

echo "NDK: $ndk"
cd "$project"
cargo build --release --lib --target aarch64-linux-android

so="$hier/app/src/main/jniLibs/arm64-v8a/libshiftalarm.so"
mkdir -p "$(dirname "$so")"
cp "$project/target/aarch64-linux-android/release/libshiftalarm.so" "$so"
ls -l "$so"
