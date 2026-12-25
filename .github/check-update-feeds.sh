set -euo pipefail

base=https://obliqueco.github.io/elaris/updates
for delay in 0 15 30 60 120 180 210; do
  sleep "$delay"
  matched=true
  while IFS= read -r feed; do
    expected="$RUNNER_TEMP/pages-site/updates/$feed"
    if ! curl --fail --silent --show-error --max-time 15 "$base/$feed" \
        --output "$RUNNER_TEMP/live-feed" || ! cmp -s "$expected" "$RUNNER_TEMP/live-feed"; then
      echo "Not yet serving the signed snapshot: $base/$feed"
      matched=false
    fi
  done < "$RUNNER_TEMP/release-feeds"
  if [[ "$matched" == true ]]; then
    echo "Public update feeds match the signed snapshot."
    exit 0
  fi
done
exit 1
