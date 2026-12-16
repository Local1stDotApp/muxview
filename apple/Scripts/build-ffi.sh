#!/usr/bin/env bash
# Builds the Rust core (ffi/) for Apple's platforms into
# apple/MuxviewRust.xcframework, which git doesn't keep: iPhone, the iOS
# Simulator on Apple silicon, and the Mac, where `swift test` runs.
# Package.swift links it into MuxviewCore. Run it after a checkout and
# whenever the Rust code changes.
set -euo pipefail
cd "$(dirname "$0")/../.."

targets=(aarch64-apple-ios aarch64-apple-ios-sim aarch64-apple-darwin)
rustup target add "${targets[@]}" >/dev/null
target=$(cargo metadata --format-version 1 --no-deps |
  python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')

export IPHONEOS_DEPLOYMENT_TARGET=17.0 MACOSX_DEPLOYMENT_TARGET=14.0
for triple in "${targets[@]}"; do
  cargo rustc --quiet -p muxview-ffi --lib --profile ffi --target "$triple" --crate-type staticlib
done

# The C header and module map, read from the library like the bindings.
cargo build --quiet -p muxview-ffi-bindgen
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
"$target/debug/uniffi-bindgen" generate "$target/aarch64-apple-darwin/ffi/libmuxview_ffi.a" \
  --language swift --out-dir "$work/swift" --no-format >/dev/null
mkdir "$work/headers"
cp "$work/swift/MuxviewRust.h" "$work/headers/"
cp "$work/swift/MuxviewRust.modulemap" "$work/headers/module.modulemap"
if ! cmp -s "$work/swift/MuxviewFFI.swift" apple/Sources/MuxviewFFI/MuxviewFFI.swift; then
  echo "apple/Sources/MuxviewFFI is not current: run ffi/generate.sh" >&2
  exit 1
fi

# Only the Swift bindings linked with the library call its C functions. Hidden,
# a framework that links both doesn't export them, and the linker drops what
# nothing calls: the notes UniFFI left for its generator above, for one.
libraries=()
for triple in "${targets[@]}"; do
  mkdir "$work/$triple"
  cp "$target/$triple/ffi/libmuxview_ffi.a" "$work/$triple/"
  xcrun nmedit -p "$work/$triple/libmuxview_ffi.a"
  libraries+=(-library "$work/$triple/libmuxview_ffi.a" -headers "$work/headers")
done
rm -rf apple/MuxviewRust.xcframework
xcodebuild -create-xcframework "${libraries[@]}" -output apple/MuxviewRust.xcframework >/dev/null
echo "apple/MuxviewRust.xcframework"
