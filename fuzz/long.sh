#!/usr/bin/env bash
# The long run before a tag (`README.md`): one target for HOURS hours, in parts of one hour of fuzzing, each with its
# own output.
# A part that stopped early (`run.sh` exit 3) is run again. A timeout is run again alone: if it passes, the clock or the
# load made it, and the part is run again; if it times out again, or on any other failure, the target stops.
# A timeout that says the clock of libFuzzer jumped back (`ALARM: working on the last Unit for -`) is run again the same
# way, but is not counted among the 40 parts run again; more than 100 of them stop the target (exit 2).
# The hours are the time each part fuzzed, which run.sh writes in target/TARGET.fuzzing, not the length of the part.
# A part that is run again counts the time it fuzzed too, once each of its units has passed alone; a part whose file is
# missing (the clock jumped while the seeds were read) counts 0.
#
# usage: long.sh TARGET HOURS
# Results in target/long/: TARGET.log, one line for each part, TARGET.N.out, the output of part N, and
# TARGET.N.<artifact>.out, the output of a timeout run again alone. A later sitting goes on with the next N.
# Exit 0 when HOURS hours are done, 1 on a failure, 2 after too many parts run again or clock jumps.
# LONG_PART=60 makes each part last 60 s instead of an hour, to try the script. A 60 s part counts 60 s, not an hour, so
# `long.sh edit 1` takes an hour whatever the part size: with 60 s parts, it runs 60 of them.
set -uo pipefail

usage="usage: long.sh TARGET HOURS"
target=${1:?$usage}
hours=${2:?$usage}
case "$hours" in
    '' | *[!0-9]* | 0) echo "$usage (HOURS is a whole number, at least 1)" >&2; exit 1 ;;
esac
part_seconds=${LONG_PART:-3600}
cd "$(dirname "$0")"
out=target/long
log=$out/$target.log
mkdir -p "$out"

say() { echo "$(date -u +%FT%TZ) $*" | tee -a "$log"; }

# The clock of run.sh: the uptime when there is /proc/uptime, else the epoch seconds (macOS).
now() {
    if [ -r /proc/uptime ]; then
        local up
        up=$(cut -d' ' -f1 /proc/uptime)
        echo "${up%.*}"
    else
        date +%s
    fi
}

# The seconds the part that just succeeded fuzzed: run.sh writes, on the clock of now(), the time at which libFuzzer
# started to fuzz, and a part that succeeded always wrote it. Fails when the file is missing.
fuzzed_seconds() {
    local start
    [ -r "target/$target.fuzzing" ] || return 1
    start=$(cat "target/$target.fuzzing")
    echo $(($(now) - start))
}

# The time fuzzed so far, in hours with one decimal: `2.4`.
hours_text() {
    awk -v s="$1" 'BEGIN { printf "%.1f", s / 3600 }'
}

# The parts of an earlier sitting are kept: go on after the last one.
part=$(find "$out" -maxdepth 1 -name "$target.*.out" 2>/dev/null | sed -n "s|^$out/$target\.\([0-9]*\)\.out$|\1|p" | sort -n | tail -n 1)
part=${part:-0}
fuzzed=0
again=0
jumps=0
say "start $target, $hours h, after part $part"
while [ "$fuzzed" -lt $((hours * 3600)) ]; do
    part=$((part + 1))
    output=$out/$target.$part.out
    bash run.sh "$target" "$part_seconds" > "$output" 2>&1
    status=$?
    # The time this part fuzzed, read now, before any unit is run again alone; empty when the file is missing.
    seconds_fuzzed=$(fuzzed_seconds) || seconds_fuzzed=""
    # What libFuzzer wrote in this part, whether or not an earlier part wrote the same file; a slow unit is not a failure.
    written=$(sed -n 's/^.*Test unit written to //p' "$output" | grep -v '/slow-unit-' || true)
    runs=$(sed -n 's/^stat::number_of_executed_units: *//p' "$output")
    # The clock of libFuzzer jumped back during a unit: its time is negative, and the unit is not slow.
    jumped=0
    if grep -q 'ALARM: working on the last Unit for -' "$output"; then jumped=1; fi
    if [ "$status" -eq 0 ]; then
        if [ -z "$seconds_fuzzed" ]; then say "part $part: run.sh wrote no time of fuzzing: stop"; exit 1; fi
        fuzzed=$((fuzzed + seconds_fuzzed))
        say "part $part: hour $(hours_text "$fuzzed") of $hours, ${runs:-?} executions"
        continue
    fi
    if [ "$status" -eq 3 ] && [ -z "$written" ]; then
        reason="stopped early"
    elif [ -n "$written" ] && ! echo "$written" | grep -qv '/timeout-[0-9a-f]*$'; then
        names=""
        while IFS= read -r file; do
            name=$(basename "$file")
            if bash run.sh "$target" --replay "$file" < /dev/null > "$out/$target.$part.$name.out" 2>&1; then
                names="${names:+$names, }$name"
            else
                say "part $part: $name times out alone too: stop"
                exit 1
            fi
        done <<< "$written"
        if [ "$jumped" -eq 1 ]; then reason="the clock jumped back"; else reason="$names passes alone"; fi
    else
        say "part $part: failed (exit $status, written: ${written:-nothing}): stop"
        exit 1
    fi
    # The time this part fuzzed counts now that each of its units has passed alone; a part whose file is missing counts 0.
    fuzzed=$((fuzzed + ${seconds_fuzzed:-0}))
    say "part $part: $reason, run again, hour $(hours_text "$fuzzed") of $hours"
    # A clock jump is not counted among the 40, but it is bounded on its own: a part whose file is missing adds no time,
    # so without a limit a run where every part jumps that way would go on for ever.
    if [ "$jumped" -eq 1 ]; then
        jumps=$((jumps + 1))
        if [ "$jumps" -gt 100 ]; then
            say "more than 100 clock jumps: stop"
            exit 2
        fi
    else
        again=$((again + 1))
        if [ "$again" -gt 40 ]; then
            say "more than 40 parts run again: stop"
            exit 2
        fi
    fi
done
say "$target: $hours h done"
