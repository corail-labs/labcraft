#!/usr/bin/env bash
# Test of `long.sh` (Linux: it reads /proc/uptime). Runs `long.sh` on a copy in a temporary folder, with a fake `run.sh`
# that writes the time of fuzzing as run.sh does, 60 s before now, so that a part counts 60 s. Four cases:
#   jumps:  the first 45 parts time out with a negative time, each unit passes alone; the others succeed. The log says
#           that the clock jumped, counts the time of those parts too (45 parts of 60 s, then 60 s: hour 0.8 at part 46),
#           and the limit of 40 is not reached; exit 0.
#   alone:  the first 3 parts time out with a positive time, and the unit passes alone: the log says so, counts their
#           time, and the others succeed; exit 0.
#   real:   every timeout has a positive time, and its unit times out alone too: exit 1, as on a crash.
#   always: every part's clock jumps, writes no time of fuzzing (the clock jumped while the seeds were read, so the part
#           counts 0), and every unit passes alone: the limit of clock jumps stops it, exit 2.
set -uo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cp "$here/long.sh" "$dir/long.sh"
cat > "$dir/run.sh" <<'FAKE'
#!/usr/bin/env bash
target=$1
mode=${FAKE_MODE:-jumps}
if [ "${2:-}" = --replay ]; then
    echo "replayed $3"
    if [ "$mode" = real ]; then exit 77; fi
    exit 0
fi
mkdir -p target
if [ "$mode" != always ]; then
    echo $(($(cut -d' ' -f1 /proc/uptime | cut -d. -f1) - 60)) > "target/$target.fuzzing"
fi
n=$(cat count 2>/dev/null || echo 0)
n=$((n + 1))
echo "$n" > count
jump() {
    echo "ALARM: working on the last Unit for -11 seconds"
    echo "==50872== ERROR: libFuzzer: timeout after 18446744073709551605 seconds"
    echo "Test unit written to ./timeout-$(printf %x "$n")"
    exit 77
}
case "$mode" in
    real)
        echo "==50872== ERROR: libFuzzer: timeout after 10 seconds"
        echo "Test unit written to ./timeout-$(printf %x "$n")"
        exit 77
        ;;
    always) jump ;;
    alone)
        if [ "$n" -le 3 ]; then
            echo "==50872== ERROR: libFuzzer: timeout after 10 seconds"
            echo "Test unit written to ./timeout-$(printf %x "$n")"
            exit 77
        fi
        ;;
    *) if [ "$n" -le 45 ]; then jump; fi ;;
esac
echo "stat::number_of_executed_units: 10"
exit 0
FAKE

fail=0
# case NAME MODE HOURS EXIT TEXT: TEXT is in the log, and must not be what `NOT` lines say.
case_run() {
    local name=$1 mode=$2 hours=$3 want=$4 text=$5 status log
    rm -rf "$dir/target" "$dir/count"
    (cd "$dir" && LONG_PART=60 FAKE_MODE="$mode" bash long.sh edit "$hours" > output.txt 2>&1)
    status=$?
    log=$(cat "$dir/target/long/edit.log" 2>/dev/null || true)
    if [ "$status" -ne "$want" ] || ! echo "$log" | grep -q "$text"; then
        echo "$log"
        echo "error: $name: long.sh exit $status, expected $want with \"$text\" in the log"
        fail=1
    else
        echo "ok: $name: exit $status, \"$text\" in the log"
    fi
    last_case_log=$log
}

case_run jumps jumps 1 0 'clock jumped back'
if echo "$last_case_log" | grep -q 'more than 40'; then
    echo "error: jumps: the clock jumps were counted among the 40 parts run again"
    fail=1
fi
if ! echo "$last_case_log" | grep -q 'part 46: hour 0.8 of 1, 10 executions'; then
    echo "$last_case_log"
    echo "error: jumps: the first part that succeeds did not count the 45 jumped parts and its own 60 s as \"hour 0.8 of 1\""
    fail=1
fi
if ! echo "$last_case_log" | grep -q 'hour 1.0 of 1'; then
    echo "$last_case_log"
    echo "error: jumps: the total did not reach \"hour 1.0 of 1\""
    fail=1
fi
case_run alone alone 1 0 'timeout-1 passes alone, run again, hour 0.0 of 1'
case_run real real 1 1 'times out alone too: stop'
case_run always always 1 2 'more than 100 clock jumps: stop'

exit "$fail"
