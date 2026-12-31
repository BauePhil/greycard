#!/bin/sh
# Build greycard and wrap it in a macOS .app bundle for local use.
#
#     scripts/dev-app.sh [--install] [--open] [-- editor arguments ...]
#
# Builds the release profile of the editor and the command line, links
# ONNX Runtime and Dawn beside them (scripts/ort-dylib.sh release; a
# no-op when nothing changed), then assembles target/dev/greycard-dev.app:
# the binaries and libraries in Contents/MacOS, the icons and license in
# Contents/Resources, and packaging/Info.plist with its own name and
# bundle id so it can sit beside the installed greycard.app without
# Launch Services confusing the two. The bundle is signed ad hoc, which
# is what Apple silicon wants and is enough for a local build that never
# carries a quarantine mark.
#
# --install copies the bundle to ~/Applications (or $APPLICATIONS), where
# Spotlight finds it and it can be pinned to the Dock. --open launches it,
# with any editor arguments after --, through `open` so it starts as a
# normal Mac app rather than as a child of this terminal. Settings,
# caches and logs are shared with the installed app, as they live under
# ~/Library rather than in the bundle.
set -eu
cd "$(dirname "$0")/.."

usage() {
    sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'
}

install=false
open=false
while [ $# -gt 0 ]; do
    case "$1" in
    --install) install=true; shift ;;
    --open) open=true; shift ;;
    --) shift; break ;;
    -h | --help) usage; exit 0 ;;
    *)
        echo "dev-app.sh: unknown option $1 (put editor arguments after --)" >&2
        exit 2
        ;;
    esac
done

if [ "$(uname -s)" != Darwin ]; then
    echo "dev-app.sh: the .app bundle is for macOS" >&2
    exit 1
fi

cargo build --release -p greycard-ui -p greycard-cli
scripts/ort-dylib.sh release

meta=$(cargo metadata --format-version 1 --no-deps)
version=$(printf '%s' "$meta" | tr '{' '\n' |
    sed -n 's/.*"name":"greycard-ui","version":"\([^"]*\)".*/\1/p' |
    head -n 1)
if [ -z "$version" ]; then
    echo "dev-app.sh: cargo metadata has no version for greycard-ui" >&2
    exit 1
fi

host=$(rustc -vV | sed -n 's/^host: //p')
case "$host" in
x86_64-*-darwin*) libs="libonnxruntime.dylib" ;;
*-darwin*) libs="libonnxruntime.dylib libwebgpu_dawn.dylib" ;;
*)
    echo "dev-app.sh: no macOS host ($host)" >&2
    exit 1
    ;;
esac

build=target/release
for f in greycard-ui greycard; do
    if [ ! -f "$build/$f" ]; then
        echo "dev-app.sh: $build/$f is missing; cargo build failed" >&2
        exit 1
    fi
done
for l in $libs; do
    if [ ! -e "$build/$l" ]; then
        fill=scripts/ort-dylib.sh
        [ "$host" = x86_64-apple-darwin ] && fill=scripts/ort-intel-mac.sh
        echo "dev-app.sh: $build/$l is missing; run $fill release first" >&2
        exit 1
    fi
done

app="target/dev/greycard-dev.app"
contents="$app/Contents"
rm -rf "$app"
mkdir -p "$contents/MacOS" "$contents/Resources"
cp "$build/greycard-ui" "$build/greycard" "$contents/MacOS/"
for l in $libs; do cp -L "$build/$l" "$contents/MacOS/"; done
chmod 0755 "$contents/MacOS/greycard-ui" "$contents/MacOS/greycard"
for l in $libs; do chmod 0644 "$contents/MacOS/$l"; done

# Same manifest as the release bundle, but with its own name and id so
# the two apps do not replace each other in Launch Services.
sed \
    -e "s/@VERSION@/$version/g" \
    -e '/<key>CFBundleIdentifier<\/key>/{n;s|org\.greycard\.greycard|org.greycard.greycard.dev|;}' \
    -e '/<key>CFBundleName<\/key>/{n;s|<string>greycard</string>|<string>greycard-dev</string>|;}' \
    -e '/<key>CFBundleDisplayName<\/key>/{n;s|<string>greycard</string>|<string>greycard-dev</string>|;}' \
    packaging/Info.plist >"$contents/Info.plist"
cp LICENSE "$contents/Resources/"
if [ -f target/dist/THIRD-PARTY-NOTICES ]; then
    cp target/dist/THIRD-PARTY-NOTICES "$contents/Resources/"
fi

iconset=target/dev/icon.iconset
rm -rf "$iconset"
for icon in greycard application-x-greycard-edit; do
    rm -rf "$iconset"
    mkdir -p "$iconset"
    for px in 16 32 128 256 512; do
        sips -s format png -z "$px" "$px" "assets/icon/$icon.svg" \
            --out "$iconset/icon_${px}x${px}.png" >/dev/null
        double=$((px * 2))
        sips -s format png -z "$double" "$double" "assets/icon/$icon.svg" \
            --out "$iconset/icon_${px}x${px}@2x.png" >/dev/null
    done
    iconutil -c icns "$iconset" -o "$contents/Resources/$icon.icns"
done
rm -rf "$iconset"

codesign --force --deep --sign - "$app" >/dev/null 2>&1
codesign --verify --deep --strict "$app"

launch=$app
if $install; then
    apps=${APPLICATIONS:-$HOME/Applications}
    mkdir -p "$apps"
    dest="$apps/greycard-dev.app"
    rm -rf "$dest"
    ditto "$app" "$dest"
    launch=$dest
    echo "installed $dest"
fi
echo "built $app ($version)"

if $open; then
    if [ $# -gt 0 ]; then
        open -a "$launch" --args "$@"
    else
        open -a "$launch"
    fi
fi
