#!/usr/bin/env bash
set -u

sentinels="$1"
worker_log="$2"

if [[ ! -s "$sentinels" || ! -f "$sentinels" || ! -f "$worker_log" ]]; then
  echo "missing signaling redaction scan input" >&2
  exit 1
fi

# Pass test fixtures via a pattern file, not as command-line arguments.
# Suppress grep diagnostics: only report a generic, non-sensitive error.
if grep -Fq -f "$sentinels" -- "$worker_log" 2>/dev/null; then
  echo "sensitive signaling fixture leaked into workerd logs" >&2
  exit 1
else
  status=$?
  if [[ "$status" != 1 ]]; then
    echo "could not scan workerd logs for sensitive signaling fixtures" >&2
    exit 1
  fi
fi
