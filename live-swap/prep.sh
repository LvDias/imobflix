# prep.sh OLD NEW [BACK]: files and the API images, one at a time. Refuses to start on a busy machine.
set -e; cd "$(dirname "$0")"; H=$PWD; R=$(git rev-parse --show-toplevel); W=${W:-$HOME/.cache/imobflix-up}
l=$(uptime | sed 's/.*averages*: *//' | awk '{print int($1)}'); [ $l -lt 12 ] || [ -n "$DRY" ] || { echo "load $l: wait"; exit 1; }
mkdir -p $W; cp *.py *.sh up.yml $W/
V3=${3:+back}; rm -f $W/back.ref; for x in old:$1 new:$2 ${3:+back:$3}; do v=${x%%:*}; r=${x#*:}; git -C $R rev-parse -q --verify "$r^{tree}" > /dev/null || { echo "$r is not here"; exit 1; }; rm -rf "$W/$v" "$W/src-$v"; mkdir -p $W/src-$v
  git -C $R archive $r backend frontend deploy | tar -x -C $W/src-$v; mv $W/src-$v/deploy $W/$v; echo "$r" > $W/$v.ref; git -C $R rev-parse --short=8 $r:backend > $W/$v.tree; done
cd $W; h() { openssl rand -hex 32; }
cat > env <<X
WEB_URL=http://localhost:4100
S3_PUBLIC_ENDPOINT=http://localhost:4190
EMAIL_FROM=Imobflix <avisos@example.com>
ALERT_EMAIL=alerta@example.com
NEXT_PUBLIC_SUPPORT_EMAIL=ajuda@example.com
WHATSAPP_GATEWAY=baileys
EVOLUTION_INSTANCE=otp-baileys
PHONE_CODE_DAILY_CEILING_CENTS=100000
WEB_IMAGE=imobflix-web:up
RUSTFS_ACCESS_KEY=swaproot
S3_ACCESS_KEY=swapapi00000
X
for v in $(grep -ohE '\$\{[A-Z0-9_]+:\?' old/compose.prod.yml new/compose.prod.yml | tr -d '${:?' | sort -u); do grep -q "^$v=" env || echo "$v=$(h)" >> env; done
for v in old new $V3; do V=$v docker compose -p imobflix-up --env-file env -f $v/compose.prod.yml -f up.yml config -q && echo "$v $(cat $v.ref): compose ok"; done
[ -n "$DRY" ] || for v in old new $V3; do t=imobflix-api:up-$(cat $v.tree); docker image inspect $t > /dev/null 2>&1 || docker build -q -t $t src-$v/backend; docker tag $t imobflix-api:up-$v; done
[ -n "$DRY" ] || docker build -q -t imobflix-web:up src-new/frontend
