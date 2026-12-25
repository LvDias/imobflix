#!/bin/sh
# Backs up the database and the files of Imobflix, encrypted, to the storage set in backup.env.
# With arguments, runs restic instead: ./backup.sh snapshots. How to use: docs/ops/backup.md.
set -eu
umask 077
cd "$(dirname "$0")"

copy='' paused=''
restic() {
  # Only its own variables: the key of the e-mails stays out.
  grep -E '^(RESTIC|AWS|B2)_' backup.env | docker run --rm -i --env-file /dev/stdin --hostname imobflix -v "$PWD:/work" -w "/work/${copy##*/}" \
    restic/restic:0.20.0@sha256:93999df80d4ac6cb148e82d2ef1fe6a81996f17ff535e772723538211b31555a "$@"
}
if [ $# -gt 0 ]; then restic "$@"; exit; fi

value() { sed -n "s/^$1=//p" backup.env; }
email() {
  # The key goes by stdin, so that it does not show in the list of processes.
  printf 'header = "Authorization: Bearer %s"\n' "$(value RESEND_API_KEY)" |
    curl -sS --fail --max-time 30 -o /dev/null -K - -H 'Content-Type: application/json' https://api.resend.com/emails \
      -d "{\"from\":\"$(value EMAIL_FROM)\",\"to\":\"$(value ALERT_EMAIL)\",\"subject\":\"$1\",\"text\":\"$2\"}"
}
container() {
  found=$(docker ps -q --filter "label=com.docker.compose.service=$1")
  [ "$(echo "$found" | wc -w)" -eq 1 ] || { echo "expected one running $1, found: $found" >&2; exit 1; }
  echo "$found"
}
finish() {
  status=$?
  [ -z "$paused" ] || docker unpause "$rustfs" >/dev/null || true
  rm -rf "$copy"
  [ $status -eq 0 ] || email 'Imobflix: o backup falhou' 'Veja /var/log/imobflix-backup.log no servidor.' || true
  exit $status
}

exec 9>backup.lock
flock -n 9 || { echo "another backup is running" >&2; exit 1; }
trap finish EXIT
trap 'exit 1' HUP INT TERM

days=$(value KEEP_DAYS)
case $days in
  '') ;;
  *[!0-9]* | ?????*) bad=yes ;;
  *) [ "$days" -ge 7 ] || bad=yes ;;
esac
[ -z "${bad:-}" ] || { echo "KEEP_DAYS must be empty or a whole number, 7 or more: $days" >&2; exit 1; }

postgres=$(container imobflix-postgres)
rustfs=$(container imobflix-rustfs)
# A run that died (power, kill -9) may have left an open copy, or the files paused.
rm -rf "$PWD"/copy.*
docker unpause "$rustfs" >/dev/null 2>&1 || true
copy=$(mktemp -d "$PWD/copy.XXXXXX")

# The database first: a file sent in between is only left over, never missing. Not compressed: restic does it.
docker exec "$postgres" pg_dump -U imobflix -Fc -Z0 imobflix > "$copy/imobflix.dump"
paused=yes
docker pause "$rustfs" >/dev/null
docker run --rm --network none --volumes-from "$rustfs:ro" -v "$copy:/copy" \
  postgres:18.7@sha256:5bf055c7e002b432aea71501b03b09c53097f68e4456a87529efb48637fae579 tar cf /copy/rustfs.tar -C /data .
docker unpause "$rustfs" >/dev/null
paused=''

restic unlock
restic backup --group-by host imobflix.dump rustfs.tar
# KEEP_DAYS empty deletes nothing. The days count back from the newest copy, so a stopped backup expires nothing.
if [ -n "$days" ]; then
  restic forget --group-by host --keep-within "${days}d" --prune --max-unused 0
fi

# On Mondays, a summary. If it does not arrive, the backup or the server stopped.
if [ "$(date +%u)" -eq 1 ]; then
  copies=$(restic snapshots --json | grep -o '"time":"[0-9-]*' | cut -d'"' -f4 | tail -n 7 | tr '\n' ' ')
  email 'Imobflix: resumo semanal do backup' "Últimas cópias, a mais nova no fim: $copies"
fi
# Docker calls a container unhealthy from the pause until the next check, and a Deploy right then stops.
tries=0
until [ "$(docker inspect -f '{{.State.Health.Status}}' "$rustfs" 2>/dev/null)" = healthy ]; do
  tries=$((tries + 1))
  [ $tries -lt 60 ] || { echo "the copy was made, but imobflix-rustfs is not healthy" >&2; exit 1; }
  sleep 1
done
echo "backup finished: $(date)"
