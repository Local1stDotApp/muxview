#!/usr/bin/env bash
# Writes the Kotlin and Swift bindings of muxview-ffi, read from the library
# itself (UniFFI's library mode). Run it after changing what ffi/src exports;
# with --check (CI) it writes nothing and fails when the committed bindings
# are not current.
set -euo pipefail
cd "$(dirname "$0")/.."

check=false
[ "${1:-}" = "--check" ] && check=true

target=$(cargo metadata --format-version 1 --no-deps |
  python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')
cargo build --quiet -p muxview-ffi -p muxview-ffi-bindgen
case "$(uname)" in
  Darwin) library="$target/debug/libmuxview_ffi.dylib" ;;
  *) library="$target/debug/libmuxview_ffi.so" ;;
esac

out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
for language in kotlin swift; do
  "$target/debug/uniffi-bindgen" generate "$library" \
    --language "$language" --out-dir "$out/$language" --no-format >/dev/null
done

# Generated file, then where it is committed. The C header and module map
# go into MuxviewRust.xcframework instead (apple/Scripts/build-ffi.sh).
files=(
  "kotlin/app/local1st/muxview/ffi/muxview.kt" "android/agent-core/src/main/kotlin/app/local1st/muxview/ffi/muxview.kt"
  "swift/MuxviewFFI.swift" "apple/Sources/MuxviewFFI/MuxviewFFI.swift"
)
stale=0
for ((i = 0; i < ${#files[@]}; i += 2)); do
  generated="$out/${files[i]}"
  committed="${files[i + 1]}"
  if $check; then
    if ! cmp -s "$generated" "$committed"; then
      echo "$committed is not current: run ffi/generate.sh" >&2
      stale=1
    fi
  else
    mkdir -p "$(dirname "$committed")"
    cp "$generated" "$committed"
  fi
done
exit $stale
