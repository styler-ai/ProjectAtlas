#!/usr/bin/env bash
# Libtest exits successfully for an empty or entirely ignored selector.
require_execution() {
  local -a status
  "$@" | awk '{ print; fflush() } /^test result: ok\. [1-9][0-9]* passed;/ { ran=1 } END { exit !ran }' && return 0
  status=("${PIPESTATUS[@]}")
  if [ "${status[0]}" -ne 0 ]; then return "${status[0]}"; fi
  echo "Native contract did not run a passing test: $*" >&2
  return 1
}
