#!/bin/sh
set -e

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

: "${KHIPU_POSTGRES_URL:?set KHIPU_POSTGRES_URL to the Postgres the example should use}"
: "${KHIPU_REDIS_URL:?set KHIPU_REDIS_URL to the Redis the example should use}"

PORT=${PORT:-8080}
export PORT
URL=${URL:-http://127.0.0.1:$PORT}
DURATION=${DURATION:-1h}
THREADS=${THREADS:-4}
CONNECTIONS=${CONNECTIONS:-100}
RATE=${RATE:-}
OUT=${OUT:-benchmarks/results/soak-backend}
KHIPU=${KHIPU:-./target/release/khipu}
AUDIT_DB="$OUT/audit.sqlite"
export AUDIT_DB

if [ -n "$RATE" ] && ! wrk --help 2>&1 | grep -q -- '--rate'; then
    echo "RATE needs the wrk2 build of wrk, the one with --rate; the installed wrk has no such flag" >&2
    exit 1
fi

mkdir -p "$OUT"
rm -f "$AUDIT_DB"
cargo build --quiet --release

"$KHIPU" examples/backend/main.kp >/dev/null 2>&1 &
SERVER=$!
WRK=
trap 'kill "$SERVER" $WRK 2>/dev/null || true' EXIT

for _ in $(seq 1 100); do
    if curl -fsS "$URL/health" >/dev/null 2>&1; then break; fi
    sleep 0.05
done

NAME="soak$(date +%s)"
curl -fsS -H "content-type: application/json" -X POST "$URL/signup" -d "{\"name\": \"$NAME\", \"password\": \"open sesame\"}" >/dev/null
TOKEN=$(curl -fsS -H "content-type: application/json" -X POST "$URL/signin" -d "{\"name\": \"$NAME\", \"password\": \"open sesame\"}" | sed 's/.*"token":"\([^"]*\)".*/\1/')
export TOKEN
curl -fsS -H "authorization: Bearer $TOKEN" -X POST "$URL/api/notes" -d "a note for the soak" >/dev/null

RSS="$OUT/rss.log"
printf 'epoch_s rss_kb\n' > "$RSS"

wrk -t"$THREADS" -c"$CONNECTIONS" -d"$DURATION" ${RATE:+-R"$RATE"} -s scripts/soak-backend.lua "$URL" > "$OUT/wrk.txt" &
WRK=$!

while kill -0 "$WRK" 2>/dev/null; do
    if kill -0 "$SERVER" 2>/dev/null; then
        rss=$(ps -o rss= -p "$SERVER" | tr -d ' ')
        printf '%s %s\n' "$(date +%s)" "${rss:-0}" >> "$RSS"
    fi
    sleep 60
done
wait "$WRK" 2>/dev/null || true

curl -fsS "$URL/metrics" > "$OUT/metrics.txt"
echo "wrk output: $OUT/wrk.txt"
echo "rss samples: $RSS"
echo "metrics at the end: $OUT/metrics.txt"
cat "$OUT/wrk.txt"
