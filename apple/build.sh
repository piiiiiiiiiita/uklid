#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if ! command -v cargo >/dev/null; then
    export PATH="$HOME/.cargo/bin:$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH"
fi
# Match the decomposed filename codesign uses to identify the main executable.
binary_name="$(plutil -extract CFBundleExecutable raw -o - apple/Info.plist | iconv -f UTF-8 -t UTF-8-MAC)"
case "${1:-macos}" in
    macos)
        sdk=macosx
        triple="$(uname -m)-apple-macos13.0"
        root=build/Úklid.app
        content="$root/Contents"
        executable="$content/MacOS/$binary_name"
        mkdir -p "$content/Resources"
        cp art/AppIcon.icns art/ridge-*.jpg "$content/Resources/"
        lib=target/release/libuklid.a
        cargo build --release --locked
        ;;
    simulator|ios)
        if [[ "$1" == simulator ]]; then
            sdk=iphonesimulator
            triple=arm64-apple-ios16.0-simulator
            rust=aarch64-apple-ios-sim
        else
            sdk=iphoneos
            triple=arm64-apple-ios16.0
            rust=aarch64-apple-ios
        fi
        if [[ -z "${UKLID_SYSROOT:-}" && -d "$PWD/target/tooling/lib/rustlib/$rust" && ! -d "$(rustc --print sysroot)/lib/rustlib/$rust" ]]; then
            UKLID_SYSROOT="$PWD/target/tooling"
        fi
        if [[ -n "${UKLID_SYSROOT:-}" ]]; then
            export CARGO_ENCODED_RUSTFLAGS=$'--sysroot\x1f'"$UKLID_SYSROOT"
        fi
        cargo build --release --locked --lib --target "$rust"
        lib="target/$rust/release/libuklid.a"
        root="build/$1/Úklid.app"
        content="$root"
        executable="$root/$binary_name"
        ;;
    *) echo "Použití: bash apple/build.sh [macos|simulator|ios]" >&2; exit 1 ;;
esac

mkdir -p "$(dirname "$executable")"
xcrun --sdk "$sdk" swiftc -target "$triple" -swift-version 6 -Osize -whole-module-optimization \
    -parse-as-library -import-objc-header apple/Uklid.h apple/*.swift "$lib" \
    -Xlinker -dead_strip -o "$executable"
cp apple/Info.plist "$content/Info.plist"
if [[ "$sdk" == macosx ]]; then
    plutil -insert CFBundleIconFile -string AppIcon.icns "$content/Info.plist"
else
    plutil -insert MinimumOSVersion -string 16.0 "$content/Info.plist"
    plutil -insert UIDeviceFamily -json '[1,2]' "$content/Info.plist"
    plutil -insert UILaunchScreen -json '{}' "$content/Info.plist"
    plutil -insert LSRequiresIPhoneOS -bool true "$content/Info.plist"
fi
if [[ "$sdk" != iphoneos ]]; then
    codesign --force --sign - "$root"
    codesign --verify --strict "$root"
fi
echo "$root"
