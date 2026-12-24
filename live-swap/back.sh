# The way back of the T4b with the prepared branch, as in next-deploy.md, section 3.
export ONE=1; . ./lib.sh
open_again() { for i in $(seq 60); do curl -fs -o /dev/null http://localhost:4100/api/health && return; sleep 1; done; stop "site did not reopen"; }
two() { pg "SELECT count(*) FROM (SELECT user_id FROM auth.members WHERE deleted_at IS NULL GROUP BY user_id HAVING count(*) > 1) t"; }
echo "######## $(cat old.ref) -> $(cat new.ref) -> back $(cat back.ref)"; c old down -v > /dev/null 2>&1; up old; fresh; change new; idx
python3 - <<'P' || stop "write on the new version"
from lib import *
s=load(); assert add(sess(s["Ana"]),"Ana depois da T4b")[0]==201
P
echo "-- zero: people in two accounts $(two)"; [ "$(two)" = 0 ] || stop "not zero"
settle; docker stop $CADDY $API > /dev/null; change back; idx
python3 - <<'P' || stop "data after the way back"
from lib import *
s=load(); assert "Ana depois da T4b" in contacts(sess(s["Ana"])); print("  written on the new version, still there")
P
fresh; load back 20
echo "-- only the invented person: taken out on the screen, count is zero, the way back works"; c old down -v > /dev/null 2>&1; up old; fresh; up new; python3 flow.py invite || stop invite; echo "  people in two accounts $(two)"
settle; docker stop $CADDY $API > /dev/null; docker start $API $CADDY > /dev/null; open_again
python3 - <<'P' || stop "take the person out"
from lib import *
s=load(); b=sess(s["Bia"]); m=[x for x in b("GET","/members") if x["email"]==s["Ana"]["email"]]; assert len(m)==1,m; r=b("DELETE","/members/"+m[0]["id"],raw=True); assert r[0]==200,r
P
settle; docker stop $CADDY $API > /dev/null; echo "  people in two accounts $(two)"; [ "$(two)" = 0 ] || stop "not zero after taking out"; change back; idx
echo "-- more than zero: the way back must refuse and change nothing"; c old down -v > /dev/null 2>&1; up old; fresh; up new; python3 flow.py invite || stop invite
echo "  people in two accounts $(two)"; settle; a="$(rows) $(sum)"; docker stop $CADDY $API > /dev/null
c back run --rm --no-deps imobflix-migrate > logs/back-refused.log 2>&1; r=$?; echo "  migrate exit $r"; grep -ioE 'could not create unique[^,]*|duplicat[^,]*' logs/back-refused.log | head -2
[ $r != 0 ] && [ "$a" = "$(rows) $(sum)" ] || stop "it did not refuse, or data changed"; idx
docker start $API $CADDY > /dev/null; open_again; echo "  site open again on the new version"; echo "BACK DONE"
