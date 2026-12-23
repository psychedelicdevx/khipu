#!/bin/bash
set -e
here=$(cd "$(dirname "$0")" && pwd)
out=${1:?where to put the programs}
common="-mcpu=native -ffp-contract=off -fno-strict-float-cast-overflow -Wall"
clang -O2 $common -fno-vectorize -fno-slp-vectorize -fno-unroll-loops "$here/weave.c" -o "$out/scalar"
clang -O3 $common "$here/weave.c" -o "$out/vector"
