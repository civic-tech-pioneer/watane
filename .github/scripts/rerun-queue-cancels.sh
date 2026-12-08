#!/usr/bin/env bash
# .github/scripts/rerun-queue-cancels.sh <owner/repo> <run id> <attempt>: reruns a run whose jobs
# GitHub cancelled because no hosted runner took them (factory/README.md, "Runner queue cancels").
# A hosted macOS arm64 job can wait 15 minutes and be cancelled with 0 steps and the annotation
# "not acquired by Runner"; a rerun gets a runner. Reruns only when every failed or cancelled job of
# that attempt is such a cancel: a real failure, or a cancel by a newer push, is left alone.
# DRY_RUN=1 prints the decision and reruns nothing.
set -euo pipefail

repo=$1 run=$2 attempt=$3

bad=$(gh api --paginate "repos/$repo/actions/runs/$run/attempts/$attempt/jobs" \
  --jq '.jobs[] | select(.conclusion == "failure" or .conclusion == "cancelled"
          or .conclusion == "timed_out") | "\(.id) \(.conclusion) \(.steps | length) \(.name)"')
[ -n "$bad" ] || { echo "no failed or cancelled job"; exit 0; }

queued=0
while read -r id conclusion steps name; do
  if [ "$conclusion" = cancelled ] && [ "$steps" = 0 ] \
     && gh api "repos/$repo/check-runs/$id/annotations" --jq '.[].message' \
        | grep -q 'not acquired by Runner'; then
    echo "queue cancel: $name"
    queued=$((queued + 1))
  else
    echo "not a queue cancel, leaving the run alone: $name ($conclusion, $steps steps)"
    exit 0
  fi
done <<<"$bad"

echo "rerunning $queued job(s) of run $run, attempt $attempt"
[ "${DRY_RUN:-}" = 1 ] || gh run rerun "$run" --failed -R "$repo"
