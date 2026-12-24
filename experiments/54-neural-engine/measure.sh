cd "$(dirname "$0")"
bin=$1 khipu=$2 rounds=$3 small=../31-weave-copies/small.kp
shift 3
names="$*"
for round in $(seq $rounds); do
    for name in $names; do
        case $name in
            pool) set -- 1 $khipu $small ;;
            engine) set -- 1 $bin/engine $bin/crunch.mlmodelc ane 100 1 ;;
            hundred) set -- 1 $khipu hundred.kp ;;
            loaded) set -- 40 $bin/engine $bin/crunch.mlmodelc ane 100 40 ;;
            start) set -- 1 $bin/engine $bin/crunch.mlmodelc ane 100 0 ;;
            whole) set -- 50 $bin/lanes whole 50 ;;
            real) set -- 25 $bin/lanes real 25 ;;
            plain) set -- 25 $bin/lanes plain 25 ;;
            pool-full) set -- 1 $khipu $bin/full.kp ;;
            pool-uneven) set -- 1 $khipu $bin/uneven.kp ;;
            full) set -- 40 $bin/translated $bin/t/full 10 40 ;;
            uneven) set -- 20 $bin/translated $bin/t/uneven 25 20 ;;
            translated) set -- 40 $bin/translated $bin/t/crunch 20 40 ;;
            tasks-128) set -- 1 $bin/engine $bin/m/s128.mlmodelc ane 100 1 ;;
            tasks-1024) set -- 5 $bin/engine $bin/m/s1024.mlmodelc ane 100 5 ;;
            tasks-4096) set -- 10 $bin/engine $bin/m/s4096.mlmodelc ane 100 10 ;;
            now) set -- 1 $bin/khipu-now $small ;;
            mock) set -- 1 /usr/bin/env KHIPU_WORKERS=1 KHIPU_BATCH=32 KHIPU_LANES=32 $bin/khipu-mock $small ;;
            shader) set -- 200 $bin/shader 200 ;;
            processor) set -- 2 $bin/engine $bin/crunch.mlmodelc cpu 100 2 ;;
        esac
        echo "$name $($bin/meter 3.8 1.5 "$@")"
    done
done
