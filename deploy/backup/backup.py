"""Copies the database and the files, encrypted, to the storage outside the server: every day at 03:30 of Brasília, when
the copy of the day is missing, and when BACKUP_NOW changes. Off without COMPOSE_PROFILES=backup, and without its variables. docs/ops/deploy.md, "The backup service".

restic reads one stream, so nothing is ever written in the clear, and a copy that stops halfway does not exist."""
import datetime
import hashlib
import hmac
import io
import json
import os
import re
import subprocess
import sys
import tarfile
import time
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree

NEEDED = ["BACKUP_REPOSITORY", "BACKUP_PASSWORD", "BACKUP_KEY_ID", "BACKUP_KEY_SECRET", "BACKUP_FILES_SECRET", "BACKUP_RESEND_KEY"]
# shortcut: Brazil has no daylight saving time since 2019, use zoneinfo if it comes back.
BRASILIA = datetime.timezone(datetime.timedelta(hours=-3))
DAY = datetime.timedelta(days=1)
PIECE = 32 * 1024 * 1024
# How a tar carries the type that the storage gives to a file.
TYPE = "SCHILY.xattr.user.mime_type"
NOTHING = hashlib.sha256(b"").hexdigest()
RESEND = "https://api.resend.com/emails"
NO_REPOSITORY, LOCKED = 10, 11
TRIES, WAIT = 3, 180


class Failed(Exception):
    """Its text goes to the log."""


def say(text):
    for name in [*NEEDED, "POSTGRES_BACKUP_PASSWORD"]:
        if name != "BACKUP_REPOSITORY" and os.environ.get(name):
            text = text.replace(os.environ[name], "***")
    print(text, flush=True)


def problems(env):
    found = [f"falta {name}" for name in [*NEEDED, "POSTGRES_BACKUP_PASSWORD"] if not env.get(name)]
    if env.get("BACKUP_REPOSITORY") and not re.match(r"s3:https?://[^/]+/.", env["BACKUP_REPOSITORY"]):
        found.append("BACKUP_REPOSITORY tem de ser s3:https://<endereço>/<bucket>")
    days = env.get("BACKUP_KEEP_DAYS", "")
    if days and not (re.fullmatch("[0-9]{1,4}", days) and int(days) >= 7):
        found.append("BACKUP_KEEP_DAYS tem de ficar vazio ou ser um número inteiro, 7 ou mais")
    if not re.fullmatch("[A-Za-z0-9-]{0,40}", env.get("BACKUP_NOW", "")):
        found.append("BACKUP_NOW aceita só letras sem acento, números e hífen, até 40")
    return found


def email(subject, text):
    try:
        body = {"from": os.environ["EMAIL_FROM"], "to": [os.environ["ALERT_EMAIL"]], "subject": subject, "text": text}
        urllib.request.urlopen(urllib.request.Request(RESEND, json.dumps(body).encode(), {
            "Authorization": f"Bearer {os.environ['BACKUP_RESEND_KEY']}", "Content-Type": "application/json",
            "User-Agent": "imobflix-backup"}), timeout=30).close()
    except Exception as error:
        say(f"o e-mail '{subject}' não saiu: {type(error).__name__} {error}")


# The stream

def signed(url, key, secret, now, method="GET", content=NOTHING):
    """AWS Signature Version 4. `content` is the SHA-256 of the body, and the storage refuses another one."""
    parts, stamp = urllib.parse.urlsplit(url), now.strftime("%Y%m%dT%H%M%SZ")
    headers = {"host": parts.netloc, "x-amz-content-sha256": content, "x-amz-date": stamp}
    names, scope = ";".join(headers), f"{stamp[:8]}/us-east-1/s3/aws4_request"
    lines = "".join(f"{name}:{value}\n" for name, value in headers.items())
    request = f"{method}\n{parts.path}\n{parts.query}\n{lines}\n{names}\n{content}"
    text = f"AWS4-HMAC-SHA256\n{stamp}\n{scope}\n{hashlib.sha256(request.encode()).hexdigest()}"
    mac = f"AWS4{secret}".encode()
    for part in [*scope.split("/"), text]:
        mac = hmac.new(mac, part.encode(), hashlib.sha256).digest()
    return {**headers, "Authorization": f"AWS4-HMAC-SHA256 Credential={key}/{scope}, SignedHeaders={names}, Signature={mac.hex()}"}


def ask(storage, key, secret, path, query=(), body=None, kind=None):
    """A GET, or a PUT when there is a body."""
    encoded = "&".join(f"{urllib.parse.quote(name, '')}={urllib.parse.quote(value, '')}" for name, value in sorted(query))
    url = f"{storage}{urllib.parse.quote(path, '/')}" + (f"?{encoded}" if encoded else "")
    now, method = datetime.datetime.now(datetime.timezone.utc), "GET" if body is None else "PUT"
    headers = signed(url, key, secret, now, method, hashlib.sha256(body or b"").hexdigest())
    if body is not None:
        headers["Content-Type"] = kind or "application/octet-stream"
    return urllib.request.urlopen(urllib.request.Request(url, body, headers, method=method), timeout=60)


def get(path, query=()):
    return ask(os.environ["FILES_URL"], "imobflix-backup", os.environ["BACKUP_FILES_SECRET"], path, query)


def names_of_files(get=get):
    after = None
    while True:
        query = [("list-type", "2")] + ([("continuation-token", after)] if after else [])
        with get("/imobflix-private", query) as answer:
            page = xml.etree.ElementTree.fromstring(answer.read())
        yield from (key.text for key in page.iterfind("{*}Contents/{*}Key"))
        after = page.findtext("{*}NextContinuationToken")
        if page.findtext("{*}IsTruncated") != "true":
            return
        if not after:
            raise Failed("the list of files stopped halfway")


def add(tar, name, size, content, kind=None):
    entry = tarfile.TarInfo(name)
    entry.size, entry.mode = size, 0o600
    if kind:
        entry.pax_headers = {TYPE: kind}
    tar.addfile(entry, content)


def stream(out, dump=("/opt/pg/pg_dump", "-h", "imobflix-postgres", "-U", "imobflix_backup", "-Fc", "-Z0", "imobflix")):
    """database/00001… put together again are the dump. Then each file, with the type that the storage gives it."""
    with tarfile.open(mode="w|", fileobj=out, format=tarfile.PAX_FORMAT) as tar:
        # The database first: a file sent in between is only left over, never missing.
        env = {"PGPASSWORD": os.environ["POSTGRES_BACKUP_PASSWORD"], "PGCONNECT_TIMEOUT": "10", "LD_LIBRARY_PATH": "/opt/pg/lib"}
        with subprocess.Popen(dump, stdout=subprocess.PIPE, env=env) as running:
            for number, piece in enumerate(iter(lambda: running.stdout.read(PIECE), b""), 1):
                add(tar, f"database/{number:05}", len(piece), io.BytesIO(piece))
        if running.returncode:
            raise Failed("o banco não foi copiado. Se o papel imobflix_backup não existe ou a senha é outra: "
                         'docs/ops/deploy.md, "The database roles"')
        copied, gone = 0, set()
        for name in names_of_files():
            try:
                with get(f"/imobflix-private/{name}") as answer:
                    add(tar, f"files/{name}", int(answer.headers["Content-Length"]), answer, answer.headers["Content-Type"])
                copied += 1
            except urllib.error.HTTPError as error:
                if error.code != 404:
                    raise Failed(f"o armazenamento dos arquivos respondeu {error.code}") from None
                gone.add(name)
        # Somebody erased it in between, unless the storage still lists it: then the content was lost.
        if gone and (lost := gone.intersection(names_of_files())):
            raise Failed(f"o armazenamento ainda lista {len(lost)} arquivos que não entrega")
    print(f"arquivos copiados: {copied}; apagados durante a cópia: {len(gone)}", file=sys.stderr)


# The copies

def restic(*arguments, accept=()):
    env = {"RESTIC_REPOSITORY": os.environ["BACKUP_REPOSITORY"], "RESTIC_PASSWORD": os.environ["BACKUP_PASSWORD"],
           "AWS_ACCESS_KEY_ID": os.environ["BACKUP_KEY_ID"], "AWS_SECRET_ACCESS_KEY": os.environ["BACKUP_KEY_SECRET"],
           **{name: os.environ[name] for name in ("PATH", "FILES_URL", "BACKUP_FILES_SECRET", "POSTGRES_BACKUP_PASSWORD")}}
    done = subprocess.run(["restic", "--no-cache", *arguments], env=env, capture_output=True, text=True)
    if done.stderr.strip():
        say(done.stderr.strip())
    if done.returncode and done.returncode not in accept:
        raise Failed(f"restic {arguments[0]}: {done.returncode}")
    return done


def with_lock(*arguments):
    """The lock of a copy that was cut is only known to be dead after 30 minutes, and one in use is never taken away."""
    for _ in range(9):
        restic("unlock")
        done = restic(*arguments, accept=[LOCKED])
        if not done.returncode:
            return say(done.stdout.strip())
        time.sleep(300)
    raise Failed(f"restic {arguments[0]}: another copy holds the storage")


def last_due(now):
    due = now.astimezone(BRASILIA).replace(hour=3, minute=30, second=0, microsecond=0)
    return due if due <= now else due - DAY


def what_to_do(now, copies, asked):
    """Whether the copy of the day is missing, and whether the one that was asked for is."""
    times = [datetime.datetime.fromisoformat(copy["time"]) for copy in copies]
    is_asked = bool(asked) and not any(f"now-{asked}" in (copy.get("tags") or []) for copy in copies)
    return not times or max(times) < last_due(now), is_asked


def of_this_site(copies, now):
    """One dated ahead, by a wrong clock or by who has the key, would count as the copy of every day."""
    ours = [copy for copy in copies if copy["hostname"] == "imobflix"]
    past = [copy for copy in ours if datetime.datetime.fromisoformat(copy["time"]) <= now]
    return past, len(ours) - len(past)


def copy_it(*arguments):
    """One file that fails undoes the whole copy, so it is tried again before the day is lost."""
    for left in reversed(range(TRIES)):
        try:
            return with_lock("backup", *arguments)
        except Failed as error:
            if not left:
                raise
            say(f"{error}. Nova tentativa em {WAIT // 60} minutos")
            time.sleep(WAIT)


def run(now):
    listed = restic("snapshots", "--json", "--no-lock", accept=[NO_REPOSITORY])
    if listed.returncode == NO_REPOSITORY:
        restic("init")
    copies = [] if listed.returncode == NO_REPOSITORY else of_this_site(json.loads(listed.stdout), now)[0]
    asked = os.environ.get("BACKUP_NOW", "")
    is_missing, is_asked = what_to_do(now, copies, asked)
    if not is_missing and not is_asked:
        return say("a cópia do dia já existe")
    copy_it("--host", "imobflix", "--group-by", "host", *(["--tag", f"now-{asked}"] if is_asked else []),
            "--stdin-filename", "imobflix.tar", "--stdin-from-command", "--", sys.executable, os.path.abspath(__file__), "stream")
    say(f"backup finished: {datetime.datetime.now(BRASILIA):%d/%m/%Y %H:%M}" + (f" ({asked})" if is_asked else ""))
    if not copies:
        email("A cópia de segurança está ligada", "A primeira cópia terminou.")
    try:
        after_the_copy(is_missing and last_due(now).weekday() == 0)
    except Exception as error:
        say(f"AVISO: a cópia foi feita, mas o que vem depois dela falhou: {type(error).__name__} {error}")
        email("A cópia foi feita, a limpeza não",
              "A cópia de hoje está guardada. O resumo ou a limpeza das antigas falhou: veja no painel o log de imobflix-backup.")


def after_the_copy(has_summary):
    listed = json.loads(restic("snapshots", "--json", "--no-lock").stdout)
    copies, ahead = of_this_site(listed, datetime.datetime.now(datetime.timezone.utc))
    # On Mondays, with the copy of the day. If it does not arrive, the backup or the server stopped.
    if has_summary:
        days = sorted(datetime.datetime.fromisoformat(copy["time"]) for copy in copies)[-7:]
        email("Resumo semanal do backup", "Últimas cópias, a mais nova no fim: "
              + ", ".join(f"{day.astimezone(BRASILIA):%d/%m/%Y}" for day in days))
    # Empty deletes nothing. The days count back from the newest copy, so a stopped backup expires nothing, and one dated
    # ahead would expire all the others.
    if days := os.environ.get("BACKUP_KEEP_DAYS"):
        if ahead:
            raise Failed(f"{ahead} com data no futuro: nenhuma antiga foi apagada")
        with_lock("forget", "--group-by", "host", "--keep-within", f"{days}d", "--prune", "--max-unused", "0")
        say("limpeza das cópias antigas: feita")


def fail(cause):
    say(f"ERRO: a cópia de segurança não foi feita. {cause}")
    if os.environ.get("BACKUP_RESEND_KEY"):
        email("O backup falhou", "Veja no painel o log de imobflix-backup.")


def main():
    if not any(os.environ.get(name) for name in NEEDED):
        say("cópia: desligada")
    elif found := problems(os.environ):
        fail("; ".join(found))
    else:
        say(f"cópia: ligada, todo dia às 03:30 de Brasília; dias guardados: {os.environ.get('BACKUP_KEEP_DAYS') or 'todos'}")
        while True:
            now = datetime.datetime.now(datetime.timezone.utc)
            try:
                run(now)
            except Failed as error:
                fail(error)
            except Exception as error:
                fail(f"{type(error).__name__}: {error}")
            while datetime.datetime.now(datetime.timezone.utc) < last_due(now) + DAY:
                time.sleep(60)
    # It stays up: one that stopped would start again forever, and a Deploy could be taken as failed.
    while True:
        time.sleep(3600)


if __name__ == "__main__":
    if sys.argv[1:] == ["stream"]:
        try:
            stream(sys.stdout.buffer)
        except Failed as failed:
            sys.exit(str(failed))
    else:
        main()
