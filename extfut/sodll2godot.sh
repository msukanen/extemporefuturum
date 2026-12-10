#!/bin/bash
#
# Compiles a .so and a .dll for extemporefuturum.
#
# If you don't want both variants, then use
#
#    -a|--android
#       for Android
#           NOTE: requires (currently) NDK 29 set up alongside cargo-ndk, and
#           ANDROID_NDK_HOME exported e.g. in '~/.bashrc'.
#    -e|--emulator
#       for the Android emulator (x86_64), alongside or instead of '-a'
#    -l|--linux
#       for Linux/WSL, and
#    -w|--windows |
#       for Windows.
#
#    -r|--release
#
set -e

# cargo-ndk looks for the NDK before cargo reads .cargo/config.toml, so the
# [env] entry there never reaches it. Take it from there if the shell has none.
if [ -z "$ANDROID_NDK_HOME" ]; then
    CARGO_CONFIG="$(dirname "${BASH_SOURCE[0]}")/../.cargo/config.toml"
    ANDROID_NDK_HOME="$(sed -n 's/^[[:space:]]*ANDROID_NDK_HOME[[:space:]]*=[[:space:]]*"\(.*\)".*/\1/p' "$CARGO_CONFIG" 2>/dev/null | head -1)"
    export ANDROID_NDK_HOME
fi
BIN_DIR="../godot/bin"
TARGET_WIN="x86_64-pc-windows-gnu"
TARGET_DROID="aarch64-linux-android"
TARGET_EMU="x86_64-linux-android"
B_LINUX=false
B_WIN64=false
DROID_AARCH64=false
DROID_X86_64=false
RELEASE=""
MODE="debug"
LIBNAM="extfut"

for arg in "$@"
do
    case $arg in
        -w|--windows)
        B_WIN64=true
        shift
        ;;
        -e|--emulator)
        DROID_X86_64=true
        shift
        ;;
        -l|--linux)
        B_LINUX=true
        shift
        ;;
        -a|--android)
        DROID_AARCH64=true
        shift
        ;;
        -r|--release)
        RELEASE="--release"
        MODE="release"
        shift
        ;;
    esac
done

if [[ "$B_LINUX" != true && "$B_WIN64" != true && "$DROID_AARCH64" != true && "$DROID_X86_64" != true ]]; then
    echo "Nothing to do. Provide at least one of '-w', '-l', '-a' and/or '-e'."
    exit 1
fi

cwd="${PWD##*/}"
if [ "$cwd" != "$LIBNAM" ]; then
    pushd . &>/dev/null
    cd "$LIBNAM"
    cwd="|rusted|"
fi

mkdir -p "$BIN_DIR"
mkdir -p "$BIN_DIR/aarch64"
mkdir -p "$BIN_DIR/x86_64"
TARGET_DIR="$(cargo metadata --format-version=1|jq -r '.target_directory')"

if [ "$B_LINUX" = true ]; then
    echo "« Linux/WSL »"
    cargo build $RELEASE
    THE_SO="$TARGET_DIR/$MODE/lib$LIBNAM.so"
    if [ "$RELEASE" != "" ]; then
        strip "$THE_SO"
        objcopy --strip-debug "$THE_SO"
    fi
    ln -sf "$THE_SO" "$BIN_DIR/lib$LIBNAM.so"
fi

if [ "$B_WIN64" = true ]; then
    echo "« Win64 »"
    cargo build --target "$TARGET_WIN" $RELEASE
    DERPLL="$TARGET_DIR/$TARGET_WIN/$MODE/$LIBNAM.dll"
    if [ "$RELEASE" != "" ]; then
        strip "$DERPLL"
    fi
    cp -f "$DERPLL" "$BIN_DIR/$LIBNAM.dll"
fi

if [ "$DROID_AARCH64" = true ]; then
    echo "« Droid 64-bit »"
    cargo ndk -t $TARGET_DROID build $RELEASE
    DROIDSO="$TARGET_DIR/$TARGET_DROID/$MODE/lib$LIBNAM.so"
    cp -f "$DROIDSO" "$BIN_DIR/aarch64/lib$LIBNAM.so"
fi

if [ "$DROID_X86_64" = true ]; then
    echo "« Droid emulator (x86_64) »"
    cargo ndk -t $TARGET_EMU build $RELEASE
    EMUSO="$TARGET_DIR/$TARGET_EMU/$MODE/lib$LIBNAM.so"
    cp -f "$EMUSO" "$BIN_DIR/x86_64/lib$LIBNAM.so"
fi

if [ "$cwd" = "|rusted|" ]; then
    popd &>/dev/null
fi
