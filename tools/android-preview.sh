#!/bin/sh
# Build and verify a locally signed arm64 NativeActivity preview. No store key needed.
set -eu
cd "$(dirname "$0")/.."
sdk="${ANDROID_HOME:?Set ANDROID_HOME to the Android SDK}"
ndk="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-}}"
: "${ndk:?Set ANDROID_NDK_HOME to the Android NDK}"
platform="${ANDROID_PLATFORM:-android-35}"
tools="$sdk/build-tools/${ANDROID_BUILD_TOOLS:-35.0.0}"
case "$(uname)" in
  Linux) host=linux-x86_64 ;;
  Darwin) host=darwin-x86_64 ;;
  *) echo "Expected macOS or Linux"; exit 1 ;;
esac
bin="$ndk/toolchains/llvm/prebuilt/$host/bin"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$bin/aarch64-linux-android28-clang"
export CC_aarch64_linux_android="$CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"
export AR_aarch64_linux_android="$bin/llvm-ar"
test -x "$CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"
test -x "$tools/aapt2"
test -f "$sdk/platforms/$platform/android.jar"
cargo build --locked --example orbit_android --target aarch64-linux-android
out="${CARGO_TARGET_DIR:-$PWD/target}"
case "$out" in /*) ;; *) out="$PWD/$out";; esac
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
lib=lib/arm64-v8a/liborbit_android.so
mkdir -p "$tmp/lib/arm64-v8a" "$out/mobile"
"$bin/llvm-strip" -o "$tmp/$lib" "$out/aarch64-linux-android/debug/examples/liborbit_android.so"
"$bin/llvm-nm" -D "$tmp/$lib" | grep ' ANativeActivity_onCreate$'
"$tools/aapt2" link -I "$sdk/platforms/$platform/android.jar" --manifest examples/portable/AndroidManifest.xml --target-sdk-version 35 -o "$tmp/app.apk"
(cd "$tmp" && zip -q -0 app.apk "$lib")
"$tools/zipalign" -P 16 -f 4 "$tmp/app.apk" "$tmp/aligned.apk"
keytool -genkeypair -alias preview -dname "CN=Canto Local Preview" -keyalg RSA -keysize 2048 -validity 30 -keystore "$tmp/local.p12" -storepass local-preview -keypass local-preview
apk="$out/mobile/Orbit-preview.apk"
"$tools/apksigner" sign --ks "$tmp/local.p12" --ks-pass pass:local-preview --out "$apk" "$tmp/aligned.apk"
"$tools/apksigner" verify --verbose "$apk"
echo "$apk"
