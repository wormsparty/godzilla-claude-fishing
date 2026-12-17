#!/bin/sh
# Release web version in dist/web: one build per graphics API, and a page that chooses.
set -eu
cd "$(dirname "$0")/.."
PATH="$PWD/.tools/bin:$PATH"
for api in webgl2 webgpu; do
    trunk build --release --features "$api" --dist "dist/web/$api" --public-url ./ web/index.html
done
# Node has the engine of Chromium: what it cannot read would stay on "Chargement…" there.
for module in dist/web/*/*.wasm; do
    node -e 'WebAssembly.compile(require("fs").readFileSync(process.argv[1])).catch((error) => {
        console.error(`${process.argv[1]}: ${error.message}`); process.exit(1); })' "$module"
done
cp web/choose.html dist/web/index.html
for api in webgl2 webgpu; do
    printf '%s, gzip: ' "$api"
    find "dist/web/$api" -type f -exec gzip -9c {} + | wc -c
done
