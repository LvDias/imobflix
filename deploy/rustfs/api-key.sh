#!/bin/sh
set -eu

: "${S3_ACCESS_KEY:?}" "${S3_SECRET_KEY:?}"

if [ "$S3_ACCESS_KEY" = "$RUSTFS_ACCESS_KEY" ]; then
  echo "S3_ACCESS_KEY must be different from RUSTFS_ACCESS_KEY" >&2
  exit 1
fi

encode() { jq -rn --arg value "$1" '$value | @uri'; }

RC_CONFIG_DIR=$(mktemp -d)
RC_HOST_root="http://$(encode "$RUSTFS_ACCESS_KEY"):$(encode "$RUSTFS_SECRET_KEY")@rustfs:9000"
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
rc admin user add root "$S3_ACCESS_KEY" "$S3_SECRET_KEY"
rc admin policy attach root imobflix-api --user "$S3_ACCESS_KEY"
