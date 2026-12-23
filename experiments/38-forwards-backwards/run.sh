#!/bin/bash
set -e
khipu=${KHIPU:-khipu}
target=${CARGO_TARGET_DIR:-target}
backwards=$target/release/backwards
work=$(mktemp -d)
trap 'rm -r "$work"' EXIT

case $1 in
check)
    $backwards check "$2"
    ;;
bisect)
    $backwards check writers.kp write_json write_base64 write_hex write_query bisect
    ;;
fixed)
    python3 fixed.py > "$work/fixed.kp"
    $backwards check "$work/fixed.kp" write_url write_date
    ;;
speed)
    $backwards speed "$2" "$3"
    ;;
deep)
    $backwards derive writers.kp write_json > "$work/reader.kp"
    cat writers.kp "$work/reader.kp" deep.kp > "$work/deep.kp"
    $khipu "$work/deep.kp"
    ;;
today)
    for short in json base64 query cookies date headers; do
        $backwards derive writers.kp write_$short > "$work/reader.kp"
        python3 - $short > "$work/tests.kp" <<'PY'
import re
import sys

head, *tests = re.split(r"\n(?=test )", open("today.kp").read())
print("\n".join([head] + [test for test in tests if test.startswith(f'test "{sys.argv[1]},')]))
PY
        cat writers.kp "$work/reader.kp" "$work/tests.kp" > "$work/today.kp"
        $khipu test "$work/today.kp" 2>&1 | grep -E "[✓✗] $short,"
    done
    ;;
*)
    echo "run.sh check <file> | bisect | fixed | speed <file> <by hand> | deep | today"
    ;;
esac
