#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
export NDK_HOME="${NDK_HOME:-$ANDROID_HOME/ndk/27.0.12077973}"
export PATH="$ANDROID_HOME/build-tools/36.0.0:$PATH"
sdk="$ANDROID_HOME/platforms/android-36/android.jar"
bin="$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CC_aarch64_linux_android="$bin/aarch64-linux-android24-clang"
export AR_aarch64_linux_android="$bin/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-Clink-arg=-Wl,-z,max-page-size=16384 --remap-path-prefix=$HOME=/build"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work"/{classes,lib/arm64-v8a} dist
apk="$PWD/dist/Wavedot-arm64.apk"
cargo build --locked -p wavedot-android --release --target aarch64-linux-android
cp "$CARGO_TARGET_DIR/aarch64-linux-android/release/libwavedot_android.so" "$work/lib/arm64-v8a/"
aapt2 compile --dir client/android/res -o "$work/res.zip"
aapt2 link -I "$sdk" --java "$work/r" --manifest client/android/AndroidManifest.xml --min-sdk-version 24 \
  --target-sdk-version 36 --version-code "${VERSION_CODE:-1}" --version-name 0.1.0 \
  -o "$work/base.apk" "$work/res.zip"
javac --release 8 -encoding UTF-8 -cp "$sdk" -d "$work/classes" client/android/java/*.java "$work/r/space/wavedot/riir/R.java"
jar cf "$work/classes.jar" -C "$work/classes" .
d8 --release --min-api 24 --lib "$sdk" --output "$work" "$work/classes.jar"
(cd "$work"; zip -q -0 base.apk classes.dex lib/arm64-v8a/libwavedot_android.so)
zipalign -P 16 -f 4 "$work/base.apk" "$work/aligned.apk"
mkdir -p -m 700 .signing
if [[ ! -e .signing/wavedot.p12 && ! -e .signing/password ]]; then
  (umask 077; openssl rand -hex 32 > .signing/password)
  keytool -genkeypair -alias wavedot -keyalg RSA -keysize 3072 -validity 10000 \
      -storetype PKCS12 -keystore .signing/wavedot.p12 -storepass:file .signing/password -dname CN=Wavedot
fi
apksigner sign --ks .signing/wavedot.p12 --ks-pass file:.signing/password \
  --v4-signing-enabled false --out "$apk" "$work/aligned.apk"
apksigner verify --verbose "$apk"
zipalign -c -P 16 4 "$apk"
echo "$apk"
