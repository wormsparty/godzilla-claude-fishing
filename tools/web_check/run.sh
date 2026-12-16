#!/bin/sh
# Opens a built web version in a headless Firefox with a temporary profile and captures it.
# usage: tools/web_check/run.sh ROOT QUERY OUT.png [SECONDS] [KEYS_HELD]
#   e.g. tools/web_check/run.sh dist/web "?api=webgl2&view=3" captures/web.png 8
here=$(dirname "$0")
tmp=$(mktemp -d)
printf 'user_pref("dom.webgpu.enabled", true);\nuser_pref("gfx.webgpu.ignore-blocklist", true);\n' > "$tmp/user.js"
python3 -m http.server 8765 --bind 127.0.0.1 -d "$1" >/dev/null 2>&1 & server=$!
firefox --headless --no-remote --profile "$tmp" --remote-debugging-port 9333 about:blank >"$tmp/log" 2>&1 & browser=$!
for _ in $(seq 40); do grep -q "WebDriver BiDi listening" "$tmp/log" && break; sleep .25; done
timeout 90 node "$here/check.mjs" 9333 "http://127.0.0.1:8765/$2" "$3" "${4:-8}" "${5:-}"
status=$?
kill $browser $server; wait $browser 2>/dev/null
rm -rf "$tmp"
exit $status
