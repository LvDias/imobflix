# Shared by swap.sh and back.sh. ONE=1 swap.sh: no migration, and the way back is tried too. ONE=0: the T4b, whose way back is restore-after-changes.md.
# Any 5xx, dropped connection, "request failed" or panic stops it and leaves the stack up.
. ./common.sh; export ONE=${ONE:?}; mkdir -p logs
logs() { docker logs $API > logs/$1-api.log 2>&1; docker logs $PG > logs/$1-pg.log 2>&1
  echo "  API: $(wc -l < logs/$1-api.log) lines, request failed $(grep -c 'request failed' logs/$1-api.log), panic $(grep -ci panic logs/$1-api.log) | restarts api $(docker inspect -f '{{.RestartCount}} oom {{.State.OOMKilled}}' $API), pg $(docker inspect -f '{{.RestartCount}} oom {{.State.OOMKilled}}' $PG), untracked child $(grep -c 'untracked child' logs/$1-pg.log)"
  grep -E 'request failed|panic' logs/$1-api.log > found.txt || return 0; cut -c1-400 found.txt; return 1; }
stop() { echo "STOP: $1. Stack left up."; exit 1; }
load() { python3 -u traffic.py $2 $3 > logs/$1-traffic.log 2>&1; r=$?; echo "-- traffic $1, exit $r"; grep -vE '^ *[0-9]+s req|^t0' logs/$1-traffic.log; logs $1 && [ $r = 0 ] || stop "$1"; }
rows() { pg "SELECT (SELECT count(*) FROM auth.users)||' people, '||(SELECT count(*) FROM auth.members)||' members, '||(SELECT count(*) FROM customers.contacts)||' customers, '||(SELECT count(*) FROM audit.records)||' audit'"; }
# The API writes the audit from a queue, a moment after the answer: count only when it is empty.
settle() { for i in $(seq 60); do [ "$(pg "SELECT count(*) FROM kernel.outbox WHERE processed_at IS NULL AND failed_at IS NULL")" = 0 ] && return; sleep 1; done; stop "events still waiting after 60 s"; }
change() { settle; a=$(rows); m=$(sum); python3 poll.py > poll.log & P=$!; sleep 1; up $1; sleep 1; kill $P; wait $P; cat poll.log; b=$(rows); echo "  $b | init: $(docker exec $PG cat /proc/1/comm)"; [ "$a $m" = "$b $(sum)" ] || stop "data changed from $a to $b"; }
fresh() { python3 flow.py setup > setup.log || { cat setup.log; stop setup; }; }
