#!/usr/bin/env bash
# usage: run.sh <emela>
# Checks each program in four settings of EMELA_OPEN: c, crg, none and rg (see README.md).
set -eu
emela=$(realpath "$1")
cd "$(dirname "$0")/programs"
check() {
  local out status=0
  out=$(EMELA_OPEN=$1 "$emela" check "$2" 2>&1) || status=$?
  if [ "$status" = 0 ]; then
    echo ok
  else
    grep -oE '^error\[E[0-9]+' <<<"$out" | grep -oE 'E[0-9]+' | sort -u | paste -sd+ - || echo "exit $status"
  fi
}
printf '%-24s %-7s %-7s %-7s %-7s\n' program c crg none rg
for f in *.emel; do
  printf '%-24s %-7s %-7s %-7s %-7s\n' "${f%.emel}" "$(check c "$f")" "$(check crg "$f")" "$(check '' "$f")" "$(check rg "$f")"
done
