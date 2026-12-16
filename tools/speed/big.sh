#!/usr/bin/env bash
# Times big programs starting and having new code put in while they run (0.33, decision 200):
# about 3,500 and 14,000 lines across many files, full of modules with states, methods,
# `update`, `enter` and `exit`, events, timers and setting up at the top of each file. They're
# written by `tests/native.rs` (`big_project`).
#
#   tools/speed/big.sh                    times target/release/cas (build it first)
#   tools/speed/big.sh old-cas new-cas    times both, side by side, for a before and after
#
# For each program it times starting (`cas run --frames 1`, the quickest of $RUNS), a reload
# of one changed method and of one whole changed file through `cas run --reload` (the first
# reload of the session, and the quickest of the reloads after it), and a frame's work (2,000
# frames, less starting, shared out). Times are in milliseconds.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
runs="${RUNS:-5}"

if [ "$#" -eq 0 ]; then
    set -- "$root/target/release/cas"
fi
for cas in "$@"; do
    if [ ! -x "$cas" ]; then
        echo "There's no cas to run at $cas. Build it first: cargo build --release" >&2
        exit 1
    fi
done

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
(cd "$root" && CAS_BIG_PROJECTS="$work" cargo test -q --release --test native write_big_projects \
    -- --ignored >/dev/null)

now() { date +%s%N; }

# The quickest of $runs starts, in milliseconds.
start_time() {
    local cas="$1" main="$2" best="" start took
    for _ in $(seq "$runs"); do
        start="$(now)"
        "$cas" run --step 0.016 --frames 1 "$main" >/dev/null
        took=$(( ($(now) - start) / 1000000 ))
        if [ -z "$best" ] || [ "$took" -lt "$best" ]; then best="$took"; fi
    done
    echo "$best"
}

# A frame's work in milliseconds: 2,001 frames less 1, the quickest of $runs each.
frame_time() {
    local cas="$1" main="$2" one="" many="" start took
    for _ in $(seq "$runs"); do
        start="$(now)"; "$cas" run --step 0.016 --frames 1 "$main" >/dev/null
        took=$(( $(now) - start )); if [ -z "$one" ] || [ "$took" -lt "$one" ]; then one="$took"; fi
        start="$(now)"; "$cas" run --step 0.016 --frames 2001 "$main" >/dev/null
        took=$(( $(now) - start )); if [ -z "$many" ] || [ "$took" -lt "$many" ]; then many="$took"; fi
    done
    awk -v a="$one" -v b="$many" 'BEGIN { printf "%.2f", (b - a) / 2000 / 1000000 }'
}

# Reloads in one `--reload` session, each after changing part1.cas on the disk with $change
# (`method`: one method's number; `file`: the same in every one of its modules), alternating
# so every reload has something new. Prints the first reload's time, then the quickest after.
reload_times() {
    local cas="$1" folder="$2" change="$3" part="$2/part1.cas" first="" best="" line start took
    cp "$part" "$work/part1.kept"
    coproc session { "$cas" run --reload --step 0.016 "$folder/main.cas"; }
    until_event() {
        while IFS= read -r line <&"${session[0]}"; do
            case "$line" in *"\"event\": \"$1\""* | *"\"event\":\"$1\""*) return 0 ;; esac
            case "$line" in *reloadMistakes* | *'"ended"'*) echo "$line" >&2; return 1 ;; esac
        done
        return 1
    }
    until_event ready
    echo '{"command": "start"}' >&"${session[1]}"
    until_event started
    sleep 1.5
    for n in 1 2 3 4 5 6; do
        local to="0.$(( 5 + n % 3 ))"
        if [ "$change" = method ]; then
            sed "0,/at +: \[d, 0, d \* 0.5\];/s//at +: [d, 0, d * $to];/" "$work/part1.kept" >"$part"
        else
            sed "s/at +: \[d, 0, d \* 0.5\];/at +: [d, 0, d * $to];/" "$work/part1.kept" >"$part"
        fi
        start="$(now)"
        echo '{"command": "reload"}' >&"${session[1]}"
        until_event reloaded
        took=$(( ($(now) - start) / 1000000 ))
        if [ -z "$first" ]; then
            first="$took"
        elif [ -z "$best" ] || [ "$took" -lt "$best" ]; then
            best="$took"
        fi
    done
    echo '{"command": "stop"}' >&"${session[1]}"
    wait "$session_PID" 2>/dev/null || true
    cp "$work/part1.kept" "$part"
    echo "$first / $best"
}

header="| Program |"
line="| --- |"
for cas in "$@"; do
    header="$header $("$cas" --version | head -n 1) |"
    line="$line ---: |"
done
echo "$header"
echo "$line"
for size in small large; do
    folder="$work/$size"
    lines="$(cat "$folder"/*.cas | wc -l | tr -d ' ')"
    for what in start method file frame; do
        case "$what" in
            start) row="| $size ($lines lines): start |" ;;
            method) row="| $size: reload one method (first / later) |" ;;
            file) row="| $size: reload one file (first / later) |" ;;
            frame) row="| $size: a frame |" ;;
        esac
        for cas in "$@"; do
            case "$what" in
                start) row="$row $(start_time "$cas" "$folder/main.cas") ms |" ;;
                method) row="$row $(reload_times "$cas" "$folder" method) ms |" ;;
                file) row="$row $(reload_times "$cas" "$folder" file) ms |" ;;
                frame) row="$row $(frame_time "$cas" "$folder/main.cas") ms |" ;;
            esac
        done
        echo "$row"
    done
done
