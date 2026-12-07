#!/usr/bin/env bash
# Deploys the images built for one commit to one environment (see docs/DEPLOYMENT.md).
#
#   scripts/deploy.sh <staging|production> <commit-sha>
#
# Needs: doctl (authenticated), docker with buildx, and these variables:
#   REGISTRY  registry.digitalocean.com/<registry name>
#   APP_ID    the App Platform app of that environment
#   APP_URL   its public address, for the health check
#
# 1. Points the environment's tag (`staging` or `production`) at the commit's images. Nothing is
#    rebuilt: production runs exactly what staging ran.
# 2. Starts an App Platform deployment and waits. Its pre-deploy job applies the migrations first;
#    if they fail, the old version keeps running.
# 3. Checks /health.
set -euo pipefail

environment=${1:?usage: deploy.sh <staging|production> <commit-sha>}
commit=${2:?usage: deploy.sh <staging|production> <commit-sha>}
: "${REGISTRY:?}" "${APP_ID:?}" "${APP_URL:?}"

if ! [[ "$commit" =~ ^[0-9a-f]{40}$ ]]; then
  echo "commit must be a full 40-character SHA, got: $commit" >&2
  exit 2
fi

case "$environment" in
  staging | production) ;;
  *) echo "unknown environment: $environment" >&2; exit 2 ;;
esac

doctl registry login --expiry-seconds 900 >/dev/null

for image in runway-backend runway-frontend; do
  source="$REGISTRY/$image:sha-$commit"
  if ! docker buildx imagetools inspect "$source" >/dev/null 2>&1; then
    echo "::error::$source doesn't exist. Only commits that passed CI on main have images: deploy one of those." >&2
    exit 1
  fi
  docker buildx imagetools create --tag "$REGISTRY/$image:$environment" "$source"
  echo "$image:$environment → sha-$commit"
done

echo "Deploying to $environment…"
phase=$(doctl apps create-deployment "$APP_ID" --wait --format Phase --no-header | tail -n 1 | tr -d ' ')
if [ "$phase" != "ACTIVE" ]; then
  echo "::error::The deployment ended in phase $phase. The previous version is still serving; see its logs in App Platform." >&2
  exit 1
fi

curl --fail --silent --show-error --retry 10 --retry-delay 6 --retry-all-errors "$APP_URL/health"
echo
echo "$environment is running $commit"
