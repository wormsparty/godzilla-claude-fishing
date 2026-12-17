#!/bin/sh
# Release web version in dist/web: one build per graphics API, and a page that chooses.
set -eu
cd "$(dirname "$0")/.."
PATH="$PWD/.tools/bin:$PATH"
for api in webgl2 webgpu; do
    trunk build --release --features "$api" --dist "dist/web/$api" --public-url ./ web/index.html
done
# Browsers keep files for a while: new assets need new addresses. See `ASSETS` in web/index.html.
digest=$(find assets -type f | LC_ALL=C sort | xargs sha256sum | sha256sum | cut -c1-16)
for page in dist/web/webgl2/index.html dist/web/webgpu/index.html; do
    sed -i "s/const ASSETS = \"\";/const ASSETS = \"$digest\";/" "$page"
    grep -q "const ASSETS = \"$digest\";" "$page"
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
