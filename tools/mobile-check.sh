#!/bin/sh
# On a Mac with Xcode and the three Rust targets installed.
set -eu
cargo check --locked -p canto-canvas --example orbit_android --target aarch64-linux-android
for sdk in iphonesimulator iphoneos; do
    case "$sdk" in
        iphonesimulator) triple=aarch64-apple-ios-sim; set -- ;;
        iphoneos) triple=aarch64-apple-ios; set -- --device ;;
    esac
    SDKROOT="$(xcrun --sdk "$sdk" --show-sdk-path)" cargo build --locked -p canto-canvas --example portable --target "$triple"
    python3 tools/ios-preview.py "$@"
done
