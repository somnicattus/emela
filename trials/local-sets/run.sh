#!/usr/bin/env bash
# usage: run.sh <emela>
# Checks each program in four settings of EMELA_QUANTIFY: none, L, LC and LCT (see README.md).
set -eu
emela=$1
cd "$(dirname "$0")/programs"
check() {
  local out status=0
  out=$(EMELA_QUANTIFY=$1 "$emela" check "$2" 2>&1) || status=$?
  if [ "$status" = 0 ]; then
    echo ok
  else
    grep -oE '^error\[E[0-9]+' <<<"$out" | grep -oE 'E[0-9]+' | sort -u | paste -sd+ - || echo "exit $status"
  fi
}
printf '%-22s %-7s %-7s %-7s %-7s\n' program none L LC LCT
for f in *.emel; do
  printf '%-22s %-7s %-7s %-7s %-7s\n' "${f%.emel}" "$(check '' "$f")" "$(check L "$f")" "$(check LC "$f")" "$(check LCT "$f")"
done
