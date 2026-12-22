#!/bin/sh
set -eu

: "${S3_ACCESS_KEY:?}" "${S3_SECRET_KEY:?}"

if [ "$S3_ACCESS_KEY" = "$RUSTFS_ACCESS_KEY" ]; then
  echo "S3_ACCESS_KEY must be different from RUSTFS_ACCESS_KEY" >&2
  exit 1
fi

encode() { jq -rn --arg value "$1" '$value | @uri'; }

RC_CONFIG_DIR=$(mktemp -d)
RC_HOST_root="http://$(encode "$RUSTFS_ACCESS_KEY"):$(encode "$RUSTFS_SECRET_KEY")@imobflix-rustfs:9000"
export RC_CONFIG_DIR RC_HOST_root

tries=0
until rc object list root/imobflix-private/ >/dev/null 2>&1; do
  tries=$((tries + 1))
  if [ "$tries" -ge 60 ]; then
    echo "the bucket imobflix-private was not created by RustFS" >&2
    exit 1
  fi
  sleep 1
done

rc admin policy create root imobflix-api /etc/rustfs/api-policy.json

entities=$(rc --json admin policy entities root --policy imobflix-api)
holders=$(echo "$entities" | jq -r '.data.policy_mappings[].users[]')
for holder in $holders; do
  accounts=$(rc --json admin service-account ls root --user "$holder")
  for account in $(echo "$accounts" | jq -r '.. | .accessKey? // empty'); do
    rc admin service-account rm root "$account"
  done
  if [ "$holder" != "$S3_ACCESS_KEY" ]; then
    rc admin user rm root "$holder"
  fi
done

rc admin user add root "$S3_ACCESS_KEY" "$S3_SECRET_KEY"
rc admin policy attach root imobflix-api --user "$S3_ACCESS_KEY"
