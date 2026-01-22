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
#    -l|--linux
#       for Linux/WSL, and
#    -w|--windows |
#       for Windows.
#
#    -r|--release
#
set -e
BIN_DIR="../godot/bin"
TARGET_WIN="x86_64-pc-windows-gnu"
TARGET_DROID="aarch64-linux-android"
B_LINUX=false
B_WIN64=false
DROID_AARCH64=false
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

if [[ "$B_LINUX" != true && "$B_WIN64" != true && "$DROID_AARCH64" != true ]]; then
    echo "Nothing to do. Provide at least one of '-w', '-l' and/or '-a'."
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

if [ "$cwd" = "|rusted|" ]; then
    popd &>/dev/null
fi
