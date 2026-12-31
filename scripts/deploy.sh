#!/bin/sh
# Build greycard and start the editor.
#
#     scripts/deploy.sh [editor arguments ...]
#
# Builds the release profile of the editor and the command line, links
# ONNX Runtime and Dawn beside them (scripts/ort-dylib.sh release; a
# no-op when nothing changed), then runs the editor with the arguments
# given, which are the editor's own: a folder to open, a raw to show.
#
# On a Mac it hands off to scripts/dev-app.sh --open instead, so the
# editor starts as target/dev/greycard-dev.app through `open`: it runs
# like any other Mac app, its log is ~/Library/Logs/greycard/greycard-ui.log
# rather than this terminal, and closing its window quits it.
# Elsewhere the editor replaces this script (exec), so its log stays in
# the terminal and Ctrl-C quits it.
set -eu
cd "$(dirname "$0")/.."

if [ "$(uname -s)" = Darwin ]; then
    exec scripts/dev-app.sh --open -- "$@"
fi

cargo build --release -p greycard-ui -p greycard-cli
scripts/ort-dylib.sh release
exec target/release/greycard-ui "$@"
