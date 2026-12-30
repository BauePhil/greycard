#!/bin/sh
# Build greycard and start the editor.
#
#     scripts/deploy.sh [editor arguments ...]
#
# Builds the release profile of the editor and the command line, links
# ONNX Runtime and Dawn beside them (scripts/ort-dylib.sh release; a
# no-op when nothing changed), then runs the editor with the arguments
# given, which are the editor's own: a folder to open, a raw to show.
# The editor replaces this script (exec), so its log stays in the
# terminal and Ctrl-C quits it.
set -eu
cd "$(dirname "$0")/.."

cargo build --release -p greycard-ui -p greycard-cli
scripts/ort-dylib.sh release
exec target/release/greycard-ui "$@"
