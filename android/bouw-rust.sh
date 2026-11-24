#!/usr/bin/env bash
# Bouwt libshiftalarm.so voor Android (arm64) op een Linux-machine met de NDK.
# Draait op VM 110; bouw-android.ps1 op de pc stuurt de bronnen en haalt het resultaat op.
#
#   bouw-rust.sh <bronmap>          schrijft <bronmap>/libshiftalarm.so
set -euo pipefail

src="${1:?bronmap}"
ndk="${ANDROID_NDK_ROOT:-$HOME/android/android-ndk-r30}"
bin="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
# minSdk 26, zoals in app/build.gradle.kts.
clang="$bin/aarch64-linux-android26-clang"

source "$HOME/.cargo/env"
export CARGO_TARGET_DIR="$HOME/.cache/shiftalarm-target"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$clang"
export CC_aarch64_linux_android="$clang"
export AR_aarch64_linux_android="$bin/llvm-ar"

cd "$src"
cargo build --release --lib --target aarch64-linux-android
cp "$CARGO_TARGET_DIR/aarch64-linux-android/release/libshiftalarm.so" "$src/libshiftalarm.so"
ls -l "$src/libshiftalarm.so"
