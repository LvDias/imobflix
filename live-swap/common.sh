cd "${W:-$HOME/.cache/imobflix-up}"
PG=imobflix-up-imobflix-postgres-1 API=imobflix-up-imobflix-api-1 CADDY=imobflix-up-imobflix-caddy-1
c() { v=$1; shift; V=$v docker compose -p imobflix-up --env-file env -f $v/compose.prod.yml -f up.yml "$@"; }
pg() { docker exec $PG psql -U imobflix -d "${2:-imobflix}" -Atc "$1"; }
up() { s=$(date +%s); c $1 up -d --wait > up.log 2>&1; r=$?; echo "== deploy $1: rc $r $(($(date +%s)-s))s"; [ $r = 0 ] || { tail -20 up.log; exit 1; }; }
idx() { echo "members_user_key: $(pg "SELECT count(*) FROM pg_indexes WHERE schemaname='auth' AND indexname='members_user_key'") | last auth migration: $(pg 'SELECT max(version) FROM auth._sqlx_migrations')"; }
dbs() { echo "databases: $(pg "SELECT string_agg(datname||' '||coalesce(datacl::text,'(default)'),' | ' ORDER BY datname) FROM pg_database WHERE datname LIKE 'imobflix%'" postgres)"; }
sum() { pg "SELECT md5(string_agg(x,'' ORDER BY x)) FROM (SELECT u::text x FROM auth.users u UNION ALL SELECT m::text FROM auth.members m UNION ALL SELECT c::text FROM customers.contacts c UNION ALL SELECT i::text FROM auth.invitations i) t"; }
g() { echo "\$ $*"; eval "$*"; r=$?; echo "   -> exit $r"; return $r; }
