# ONE=1: no migration, and the way back is tried too. ONE=0: the T4b; its ways back are in back.sh.
. ./lib.sh
for R in ${ROUNDS:-1 2}; do echo "######## ROUND $R $(date +%T) $(cat old.ref) -> $(cat new.ref) load $(uptime | sed "s/.*load/load/")"
  c old down -v > /dev/null 2>&1; up old; idx; fresh
  load $R-old 40 & T=$!; sleep 6
  if [ $ONE = 0 ]; then docker exec $PG psql -U imobflix -d imobflix -qAtc "BEGIN; SELECT count(*) FROM auth.members; SELECT pg_sleep(9); ROLLBACK" > /dev/null & B=$!
    sleep 1; c new run --rm --no-deps imobflix-migrate > logs/$R-busy.log 2>&1; echo "-- busy table: exit $? $(grep -io 'lock timeout' logs/$R-busy.log | head -1)"; idx; wait $B; fi
  sleep $((3+R)); c new run --rm --no-deps imobflix-migrate > logs/$R-migrate.log 2>&1; r=$?; echo "-- migrate with the old API serving: exit $r"; idx; wait $T || exit 1; [ $r = 0 ] || stop migrate
  echo "-- deploy of the new version"; change new; fresh; if [ $ONE = 1 ]; then load $R-new 30; else load $R-new 30 new; fi
  if [ $ONE = 1 ]; then echo "-- the way back"; change old; fresh; load $R-back 20; fi
done; echo "ALL ROUNDS DONE"
