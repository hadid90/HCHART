#!/bin/bash
# Builds target/android/HChart-unsigned.apk. Needs the Android SDK (ANDROID_HOME), an NDK
# (ANDROID_NDK_HOME), a JDK and the Rust targets. Usage: android/build.sh [arm64-v8a armeabi-v7a x86_64]
set -euo pipefail
cd "$(dirname "$0")/.."
ABIS=("${@:-arm64-v8a}")
MIN=26
TARGET=34
TOOLS=$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1)
JAR=$(ls -d "$ANDROID_HOME"/platforms/android-*/android.jar | sort -V | tail -1)
BIN=$(ls -d "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*/bin | head -1)
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
IFS=. read -r A B C <<< "$VERSION"
OUT=target/android
rm -rf "$OUT"
mkdir -p "$OUT/classes" "$OUT/apk" "$OUT/gen"

for abi in "${ABIS[@]}"; do
  case $abi in
    arm64-v8a) rust=aarch64-linux-android; clang=aarch64-linux-android ;;
    armeabi-v7a) rust=armv7-linux-androideabi; clang=armv7a-linux-androideabi ;;
    x86_64) rust=x86_64-linux-android; clang=x86_64-linux-android ;;
    *) echo "unknown ABI $abi"; exit 1 ;;
  esac
  up=$(echo "$rust" | tr a-z- A-Z_)
  low=$(echo "$rust" | tr - _)
  export "CARGO_TARGET_${up}_LINKER=$BIN/$clang$MIN-clang"
  # Newer phones use 16 KB memory pages.
  export "CARGO_TARGET_${up}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384"
  export "CC_$low=$BIN/$clang$MIN-clang" "AR_$low=$BIN/llvm-ar"
  cargo build --release --lib --target "$rust"
  mkdir -p "$OUT/apk/lib/$abi"
  cp "target/$rust/release/libhchart.so" "$OUT/apk/lib/$abi/"
done

"$TOOLS/aapt2" compile --dir android/res -o "$OUT/res.zip"
"$TOOLS/aapt2" link -I "$JAR" --manifest android/AndroidManifest.xml --min-sdk-version $MIN --target-sdk-version $TARGET \
  --version-code $((A * 10000 + B * 100 + C)) --version-name "$VERSION" --java "$OUT/gen" -o "$OUT/base.apk" "$OUT/res.zip"
javac --release 8 -Xlint:-options -cp "$JAR" -d "$OUT/classes" $(find android/java "$OUT/gen" -name '*.java')
"$TOOLS/d8" --release --min-api $MIN --lib "$JAR" --output "$OUT/apk" $(find "$OUT/classes" -name '*.class')
(cd "$OUT/apk" && zip -q ../base.apk classes.dex && zip -q -0 -r ../base.apk lib)
"$TOOLS/zipalign" -P 16 -f 4 "$OUT/base.apk" "$OUT/HChart-unsigned.apk"
ls -l "$OUT/HChart-unsigned.apk"
