#!/usr/bin/env bash
# Targeted, measured disk reclaim for GitHub-hosted runners.
#
# Replaces lumbroso-commons/free-disk-space: it removes only the large
# preinstalled trees this repo's jobs never use, in parallel, and stops once
# the requested free space is reached. It never runs apt purge or docker prune.
#
#   bash shared/ci/free_disk.sh [GB] [--tool-cache] [--dry-run]
#
# GB          free space wanted on / (default 30)
# --tool-cache  also remove /opt/hostedtoolcache
# --dry-run     print the plan, delete nothing
set -euo pipefail

want=30
tool_cache=0
dry=0
for arg in "$@"; do
  case "$arg" in
    --tool-cache) tool_cache=1 ;;
    --dry-run) dry=1 ;;
    -h | --help)
      sed -n '2,12p' "$0"
      exit 0
      ;;
    '' | *[!0-9]*)
      echo "free_disk.sh: unknown argument: $arg" >&2
      exit 2
      ;;
    *) want=$arg ;;
  esac
done

targets=(
  /usr/local/lib/android
  /usr/share/dotnet
  /opt/ghc
  /usr/local/.ghcup
  /usr/share/swift
  /usr/local/share/powershell
  /usr/local/share/chromium
)
if [ "$tool_cache" -eq 1 ]; then
  targets+=(/opt/hostedtoolcache)
fi

avail_gb() {
  df -BG --output=avail / | tail -n 1 | tr -dc '0-9'
}

start=$SECONDS
echo "== disk before (want ${want}G free)"
df -BG /
have=$(avail_gb)

if [ "$have" -ge "$want" ]; then
  echo "already ${have}G free, nothing to remove"
  want_more=0
else
  want_more=1
fi

present=()
if [ "$want_more" -eq 1 ]; then
  for t in "${targets[@]}"; do
    [ -e "$t" ] && present+=("$t")
  done
fi

if [ "$dry" -eq 1 ]; then
  echo "== plan (dry run, nothing deleted)"
  for t in "${targets[@]}"; do
    echo "would remove: $t"
  done
  echo "wall time: $((SECONDS - start))s"
  exit 0
fi

# Remove in parallel batches, then wait; stop once enough space is free.
batch=4
i=0
while [ "$i" -lt "${#present[@]}" ]; do
  pids=()
  for t in "${present[@]:i:batch}"; do
    echo "removing $t"
    sudo rm -rf "$t" &
    pids+=("$!")
  done
  for pid in "${pids[@]}"; do
    wait "$pid" || echo "warning: a removal failed (pid $pid)" >&2
  done
  i=$((i + batch))
  if [ "$(avail_gb)" -ge "$want" ]; then
    echo "reached ${want}G free, stopping early"
    break
  fi
done

echo "== disk after"
df -BG /
now=$(avail_gb)
echo "free: ${now}G (wanted ${want}G), wall time: $((SECONDS - start))s"
if [ "$now" -lt "$want" ]; then
  echo "warning: only ${now}G free, wanted ${want}G" >&2
fi
