#!/usr/bin/env bash
# Builds the Android app and packages it as a signed APK.
#
# cargo-makepad builds a working APK, but with no launcher icon and with
# permissions (camera, location, Bluetooth, storage) this app never uses.
# This script takes the compiled code out of that APK and packages it again
# with the manifest and icons in this folder.
#
# Needs cargo-makepad 1.0 with its Android toolchain installed:
#   cargo makepad android install-toolchain
# cargo-makepad keeps that toolchain inside its own source folder, so point
# MAKEPAD_TOOLS at it:
#   MAKEPAD_TOOLS=~/makepad/tools/cargo_makepad crates/mobile/android/build-apk.sh
#
# Signs with cargo-makepad's debug key unless KEYSTORE, KEY_ALIAS and
# KEYSTORE_PASS say otherwise. Android only updates an installed app from an
# APK signed with the same key.
set -euo pipefail

PACKAGE=io.github.rarox0.musicengine
CRATE=music-engine-mobile
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"

: "${MAKEPAD_TOOLS:?Set MAKEPAD_TOOLS to the cargo-makepad source folder, tools/cargo_makepad}"
SDK="$(find "$MAKEPAD_TOOLS" -maxdepth 1 -type d -name 'android_33_*' | head -n 1)"
[ -n "$SDK" ] || { echo "No Android toolchain in $MAKEPAD_TOOLS; run: cargo makepad android install-toolchain" >&2; exit 1; }
TOOLS="$(find "$SDK/build-tools" -mindepth 1 -maxdepth 1 -type d | head -n 1)"
ANDROID_JAR="$(find "$SDK/platforms" -name android.jar | head -n 1)"
JAVA="$SDK/openjdk/bin/java"
KEYSTORE="${KEYSTORE:-$MAKEPAD_TOOLS/debug.keystore}"
KEY_ALIAS="${KEY_ALIAS:-androiddebugkey}"
KEYSTORE_PASS="${KEYSTORE_PASS:-android}"

cd "$ROOT"
APK_DIR="$ROOT/target/makepad-android-apk/$CRATE/apk"
rm -rf "$APK_DIR"
cargo makepad android --package-name="$PACKAGE" --app-label="Music Engine" \
    build -p "$CRATE" --release

BUILT="$(find "$APK_DIR" -name '*.apk' ! -name '*unaligned*' | head -n 1)"
WORK="$ROOT/target/music-engine-apk"
OUT="$WORK/music-engine.apk"
rm -rf "$WORK"
mkdir -p "$WORK/parts"
(cd "$WORK/parts" && unzip -q "$BUILT" 'classes.dex' 'lib/*' 'assets/*')

"$TOOLS/aapt" package -f -F "$WORK/unaligned.apk" -I "$ANDROID_JAR" \
    -M "$HERE/AndroidManifest.xml" -S "$HERE/res"

# The compiled Java refers to resources by number, so the numbers in the
# new package must match the ones it was compiled against.
ids() { "$TOOLS/aapt" dump resources "$1" | grep -oE 'spec resource 0x[0-9a-f]+ [^ ]+:(menu|id)/[a-z_]+' | sed "s/ [^ ]*:/ /" | sort; }
if [ "$(ids "$BUILT")" != "$(ids "$WORK/unaligned.apk")" ]; then
    echo "Resource numbers changed between cargo-makepad's package and ours." >&2
    exit 1
fi

(cd "$WORK/parts" && find . -type f | sed 's|^\./||' | xargs "$TOOLS/aapt" add "$WORK/unaligned.apk" > /dev/null)
"$TOOLS/zipalign" -f 4 "$WORK/unaligned.apk" "$OUT"
"$JAVA" -jar "$TOOLS/lib/apksigner.jar" sign --ks "$KEYSTORE" \
    --ks-key-alias "$KEY_ALIAS" --ks-pass "pass:$KEYSTORE_PASS" "$OUT"
"$JAVA" -jar "$TOOLS/lib/apksigner.jar" verify "$OUT"
echo "Built $OUT"
