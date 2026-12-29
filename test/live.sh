#!/bin/sh
# Runs a command against a new short server: test/live.sh <short> <command…>
# The command gets the server's address in SHORT_URL and a key in SHORT_KEY.
set -eu
short=$1
shift
port=${PORT:-20998}
dir=$(mktemp -d)
LISTEN=127.0.0.1:$port BASE_URL=http://localhost:$port DATA_DIR=$dir/data BLOCKLIST_URL=0 "$short" 2>"$dir/log" &
server=$!
trap 'kill $server; wait $server || true; rm -rf "$dir"' EXIT

code=
for _ in $(seq 50); do
	code=$(sed -n 's/.*enter the code //p' "$dir/log")
	[ -n "$code" ] && curl -fs --noproxy '*' "localhost:$port/healthz" >/dev/null && break
	sleep 0.1
done
[ -n "$code" ] || { cat "$dir/log" >&2; exit 1; }

rpc() {
	curl -fsS --noproxy '*' -b "$dir/jar" -c "$dir/jar" -H 'Content-Type: application/json' \
		-d "$2" "localhost:$port/short.ShortService/$1"
}
rpc FinishSetup "{\"code\":\"$code\",\"email\":\"sdk@example.com\",\"password\":\"correct horse\",\"retentionDays\":365}" >/dev/null
SHORT_KEY=$(rpc CreateApiKey '{"name":"SDK","permissions":["links","users","metrics"]}' | jq -r .secret)
export SHORT_KEY SHORT_URL="http://localhost:$port" NO_PROXY=localhost
"$@"
