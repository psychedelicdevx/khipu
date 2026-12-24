cd "$(dirname "$0")/.."
bin=$1 small=../31-weave-copies/small.kp
grep -v Process.exit split/queue.kp > $bin/queue.kp
P=$bin/khipu-spent M=$bin/khipu-mock
python3 split/count.py $bin/khipu-now 7 split/{empty,alone,spawn,reply,calls}.kp hundred.kp $small
python3 split/parts.py $P 7 $small 10 4 2 1
python3 split/parts.py $P 7 $bin/queue.kp 0
python3 split/parts.py $P 7 split/reply.kp 10
timed() { for i in 1 2 3 4 5 6 7; do env "$@" /usr/bin/time -p $M $small 2>&1 >/dev/null | tr '\n' ' '; done; echo "| $*"; }
for i in 1 2 3 4 5 6 7; do KHIPU_WORKERS=0 /usr/bin/time -p $P split/queue.kp 2>&1 >/dev/null | tr '\n' ' '; done; echo "| queue alone"
for n in 10 4 2 1; do timed KHIPU_WORKERS=$n; done
for n in 10 4 2 1; do timed KHIPU_WORKERS=$n KHIPU_BATCH=32 KHIPU_LANES=32; done
timed KHIPU_WORKERS=10 KHIPU_BATCH=64 KHIPU_LANES=32
timed KHIPU_WORKERS=10 KHIPU_BATCH=32 KHIPU_LANES=4
timed KHIPU_WORKERS=2 KHIPU_BATCH=32 KHIPU_LANES=4
