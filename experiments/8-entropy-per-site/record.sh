#!/bin/sh
set -u
bin=$1 out=$2
mkdir -p "$out"
run() { name=$1; shift; KHIPU_PROBE="$out/$name.jsonl" "$bin" "$@" >"$out/$name.txt" 2>&1 || echo "$name exited $?"; }

if [ "${3:-}" = benchmarks ]; then
    for file in benchmarks/cpu/*.kp benchmarks/collections/*.kp benchmarks/strings/*.kp benchmarks/functions/*.kp benchmarks/concurrency/*.kp; do
        run "bench-$(basename "$file" .kp)" "$file"
    done
    exit
fi

run test-prelude test src/prelude.kp
for file in examples/*.kp examples/modules/*.kp; do
    run "test-$(basename "$(dirname "$file")")-$(basename "$file" .kp)" test "$file"
done
for file in examples/*.kp examples/modules/main.kp; do
    run "example-$(basename "$file" .kp)" "$file"
done
serve() { name=$1; file=$2; KHIPU_PROBE="$out/$name.jsonl" PORT=8080 "$bin" "$file" >"$out/$name.txt" 2>&1 & server=$!; sleep 3; }
stop() { kill -INT $server; wait $server; }
at=http://127.0.0.1:8080
serve server-notes examples/web/server.kp
for path in / /notes /missing; do curl -s "$at$path" >/dev/null; done
curl -s -d "first note" $at/notes >/dev/null
curl -s -d "  " $at/notes >/dev/null
run example-fetch examples/web/fetch.kp
curl -s $at/ >/dev/null
stop
serve server-routes benchmarks/http/server.kp
for path in /hello "/json?a=1&b=2" /json /file /missing /hello; do curl -s "$at$path" >/dev/null; done
curl -s -d "x" $at/hello >/dev/null
stop
