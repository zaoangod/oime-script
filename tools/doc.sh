#!/bin/sh
# 仅供仓库维护使用。把工具和 rustdoc 中间文件留在 target 下。
set -eu
cd "$(dirname "$0")/.."
mkdir -p target
rustc --edition=2024 tools/generate_doc.rs -o target/generate_doc
exec target/generate_doc "$@"
