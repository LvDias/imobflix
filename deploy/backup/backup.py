"""Copies the database and the files, encrypted, to the storage outside the server: every day at 03:30 of Brasília, when
the copy of the day is missing, and when BACKUP_NOW changes. Off without COMPOSE_PROFILES=backup, and without its variables. docs/ops/deploy.md, "The backup service".

restic reads one stream, so nothing is ever written in the clear, and a copy that stops halfway does not exist."""
import collections
import datetime
import hashlib
import hmac
import http.client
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
# A person who takes their photo out has the file erased a moment before the database says so.
SECOND_LOOK = 60
# The storage may say nothing for this long. When this many files stop in the middle, it is not them: a day would go by waiting.
SILENCE, STALLED = 60, 10
# After BACKUP_KEEP_DAYS, for the last copy that has every file, while the new ones miss some.
EXTRA_DAYS = datetime.timedelta(days=14)
COMPLETE, INCOMPLETE = "complete", "incomplete"
# In a copy: the paths of the files that are missing. Without it, nobody could check.
MISSING = "check/missing.txt"


class Failed(Exception):
    """Its text goes to the log."""


class Cut(Exception):
    """The answer began, and stopped before its end."""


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


def email(subject, text, once=None):
    """With `once`, Resend sends a single one for that word in 24 hours."""
    try:
        body = {"from": os.environ["EMAIL_FROM"], "to": [os.environ["ALERT_EMAIL"]], "subject": subject, "text": text}
        urllib.request.urlopen(urllib.request.Request(RESEND, json.dumps(body).encode(), {
            "Authorization": f"Bearer {os.environ['BACKUP_RESEND_KEY']}", "Content-Type": "application/json",
            "User-Agent": "imobflix-backup", **({"Idempotency-Key": once} if once else {})}), timeout=30).close()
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
    return urllib.request.urlopen(urllib.request.Request(url, body, headers, method=method), timeout=SILENCE)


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


def whole(name):
    """The content and the type. In memory, because what already entered a tar cannot be taken back: the site takes files of up to 20 MB."""
    with get(f"/imobflix-private/{name}") as answer:
        int(answer.headers["Content-Length"])  # Without a size, nobody could tell that it was cut.
        try:
            return answer.read(), answer.headers["Content-Type"]
        except (http.client.HTTPException, OSError) as error:
            raise Cut from error


def expect_to_deliver(known):
    """Right after a file is cut again: a file that already came whole has to come once more. If not, what fell is the
    network or the storage, and no file is lost."""
    try:
        if known:
            whole(known)
        else:
            collections.deque(names_of_files(), maxlen=0)
    except Exception:
        raise Failed("o armazenamento dos arquivos parou de entregar no meio da cópia") from None


def asked_twice(busy):
    """Every file, and at the end the ones put in `busy`, once more: RustFS answers 503 for a file whose content it lost, and
    also when it has too much to do. An answer that is cut may be a damaged file, or the network."""
    for name in names_of_files():
        yield name, False
    if busy:
        time.sleep(SECOND_LOOK)
    for name in busy:
        yield name, True


def add(tar, name, size, content, kind=None):
    entry = tarfile.TarInfo(name)
    entry.size, entry.mode = size, 0o600
    if kind:
        entry.pax_headers = {TYPE: kind}
    tar.addfile(entry, content)


def of_the_database():
    return {"PGPASSWORD": os.environ["POSTGRES_BACKUP_PASSWORD"], "PGCONNECT_TIMEOUT": "10", "LD_LIBRARY_PATH": "/opt/pg/lib"}


def cited():
    """The files that the database mentions now: the path, and who mentions it, by ids."""
    done = subprocess.run(["/opt/pg/psql", "-X", "-h", "imobflix-postgres", "-U", "imobflix_backup", "-d", "imobflix", "-v", "ON_ERROR_STOP=1",
                           "-At", "-F", "\t", "-f", "/opt/cited.sql"], env=of_the_database(), capture_output=True, text=True, timeout=600)
    if done.returncode:
        raise Failed(done.stderr.strip() or f"psql: {done.returncode}")
    return dict(line.split("\t") for line in done.stdout.split("\n") if line)


def missing_of(before, copied, cited):
    """Mentioned from before the copy until now, and not in it: what was sent or erased meanwhile is on one side only."""
    missing = before.keys() - copied
    for wait in (0, SECOND_LOOK):
        if missing:
            time.sleep(wait)
            missing &= cited().keys()
    return {path: before[path] for path in sorted(missing)}


def stream(out, dump=("/opt/pg/pg_dump", "-h", "imobflix-postgres", "-U", "imobflix_backup", "-Fc", "-Z0", "imobflix"), cited=cited):
    """database/00001… put together again are the dump. Then each file, with the type that the storage gives it. At the
    end, what is missing: a copy without a file is worth more than none, and is never called complete."""
    try:
        before, cause = cited(), None
    except Exception as error:
        before, cause = {}, error
    with tarfile.open(mode="w|", fileobj=out, format=tarfile.PAX_FORMAT) as tar:
        # The database first: a file sent in between is only left over, never missing.
        with subprocess.Popen(dump, stdout=subprocess.PIPE, env=of_the_database()) as running:
            for number, piece in enumerate(iter(lambda: running.stdout.read(PIECE), b""), 1):
                add(tar, f"database/{number:05}", len(piece), io.BytesIO(piece))
        if running.returncode:
            raise Failed("o banco não foi copiado. Se o papel imobflix_backup não existe ou a senha é outra: "
                         'docs/ops/deploy.md, "The database roles"')
        copied, gone, busy, stalled, known, largest = set(), 0, [], 0, None, -1
        for name, is_last in asked_twice(busy):
            # Everything of an account in one file, for 24 hours only: never outside the server.
            if "/account-exports/" in name:
                continue
            try:
                content, kind = whole(name)
                add(tar, f"files/{name}", len(content), io.BytesIO(content), kind)
                copied.add(name)
                if len(content) > largest:
                    known, largest = name, len(content)
            except Cut as cut:
                if is_last:
                    expect_to_deliver(known)
                    gone += 1
                else:
                    busy.append(name)
                    stalled += isinstance(cut.__cause__, TimeoutError)
                    if stalled == STALLED:
                        raise Failed(f"o armazenamento dos arquivos parou de responder no meio de {STALLED} arquivos") from None
            except urllib.error.HTTPError as error:
                if error.code == 503 and not is_last:
                    busy.append(name)
                elif error.code in (404, 503):
                    gone += 1
                else:
                    raise Failed(f"o armazenamento dos arquivos respondeu {error.code}") from None
        try:
            if cause:
                raise cause
            missing = missing_of(before, copied, cited)
            paths = "".join(f"{path}\n" for path in missing).encode()
            add(tar, MISSING, len(paths), io.BytesIO(paths))
        except Exception as error:
            cause = error
    print(f"arquivos copiados: {len(copied)}; listados e não entregues: {gone}", file=sys.stderr)
    if cause:
        return print(f"não deu para conferir: {type(cause).__name__} {cause}", file=sys.stderr)
    for who in list(missing.values())[:50]:
        print(f"falta: {who}", file=sys.stderr)
    kinds = collections.Counter(who.split(";")[0] for who in missing.values())
    print(f"conferência: {json.dumps({'cited': len(before), 'missing': kinds}, ensure_ascii=False)}", file=sys.stderr)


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
            say(done.stdout.strip())
            return done
        time.sleep(300)
    raise Failed(f"restic {arguments[0]}: another copy holds the storage")


def last_due(now):
    due = now.astimezone(BRASILIA).replace(hour=3, minute=30, second=0, microsecond=0)
    return due if due <= now else due - DAY


def what_to_do(now, copies, asked):
    """Whether the copy of the day is missing, and whether the one that was asked for is. One without a mark was cut before
    anybody knew if it is whole: it does not count."""
    checked = [copy for copy in copies if is_checked(copy)]
    is_asked = bool(asked) and not any(f"now-{asked}" in copy["tags"] for copy in checked)
    return not any(time_of(copy) >= last_due(now) for copy in checked), is_asked


def is_checked(copy):
    return bool({COMPLETE, INCOMPLETE} & set(copy.get("tags") or []))


def unchecked(now, copies, asked):
    """How many of the day have no mark; with a word, of those made for it, so a new word can always be tried."""
    return sum(not is_checked(copy) and time_of(copy) >= last_due(now) and (not asked or f"now-{asked}" in (copy.get("tags") or []))
               for copy in copies)


def of_this_site(copies, now):
    """One dated ahead, by a wrong clock or by who has the key, would count as the copy of every day."""
    ours = [copy for copy in copies if copy["hostname"] == "imobflix"]
    past = [copy for copy in ours if time_of(copy) <= now]
    return past, len(ours) - len(past)


def day_of(time):
    return f"{time.astimezone(BRASILIA):%d/%m/%Y}"


def time_of(copy):
    return datetime.datetime.fromisoformat(copy["time"])


def last_complete(copies):
    return max((time_of(copy) for copy in copies if COMPLETE in (copy.get("tags") or [])), default=None)


def expired(copies, days):
    """The days count back from the newest copy, so a stopped backup expires nothing. The last complete one has more
    time: what the storage lost since then is in it. Not forever, because it also has what people asked to erase."""
    newest, whole, keep = max(map(time_of, copies)), last_complete(copies), datetime.timedelta(days=days)
    return [copy["id"] for copy in copies if time_of(copy) < newest - keep - (EXTRA_DAYS if time_of(copy) == whole else datetime.timedelta())]


def check(done):
    """What the copy said about itself, written on it. Only a mark says that it is complete, so one that fails to be
    marked is never taken for a good one."""
    found, saved = re.search(r"conferência: (\{.*\})", done.stderr), re.search(r"snapshot ([0-9a-f]+) saved", done.stdout)
    if not found or not saved:
        return None
    result = json.loads(found[1])
    try:
        with_lock("tag", "--add", INCOMPLETE if result["missing"] else COMPLETE, saved[1])
    except Failed as error:
        say(f"a cópia ficou sem a marca: {error}")
        return result if result["missing"] else None
    return result


def tell_what_is_missing(result, now, copies):
    whole, days = last_complete(copies), os.environ.get("BACKUP_KEEP_DAYS")
    until = whole and days and whole + datetime.timedelta(days=int(days)) + EXTRA_DAYS
    if not whole or (until and until < now):
        before = "Não há nenhuma cópia completa guardada."
    elif not until:
        before = f"A última cópia completa é de {day_of(whole)}."
    else:
        before = (f"A última cópia completa, de {day_of(whole)}, será apagada em {day_of(until)}. "
                  "Depois disso, não dá mais para recuperar esses arquivos por ela.")
    where = "Veja no painel o log de imobflix-backup."
    if result is None:
        say("ERRO: cópia guardada, mas não conferida")
        return email("Cópia não conferida", "A cópia de hoje foi guardada, mas não deu para conferir se falta algum arquivo.\n\n"
                     f"{before}\n\n{where}")
    missing, number = result["missing"], lambda count: f"{count:,}".replace(",", ".")
    total = f"{number(sum(missing.values()))} de {number(result['cited'])} arquivos"
    say(f"ERRO: cópia incompleta, faltam {total}")
    email("Cópia incompleta: faltam arquivos", f"A cópia de hoje foi guardada, com o banco inteiro. Faltam {total}:\n"
          + "".join(f"- {kind}: {number(count)}\n" for kind, count in missing.items()) + f"\n{before}\n\n{where}")


def copy_it(*arguments):
    """What fails halfway undoes the whole copy, so it is tried again before the day is lost."""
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
    # Each start reads the database and every file: a container that dies before the mark, always, would do it forever.
    if (number := unchecked(now, copies, asked if is_asked else "")) >= TRIES:
        say(f"ERRO: {number} cópias sem marca desde as 03:30: não faço outra até as próximas 03:30")
        return email("Cópia não conferida", f"{TRIES} cópias de hoje ou mais não puderam ser conferidas. A próxima tentativa é às "
                     "03:30 de Brasília.\n\nVeja no painel o log de imobflix-backup.", f"imobflix-backup-unchecked-{last_due(now):%Y-%m-%d}")
    if number:
        say("a última cópia ficou sem marca: fazendo outra")
    done = copy_it("--host", "imobflix", "--group-by", "host", *(["--tag", f"now-{asked}"] if is_asked else []),
            "--stdin-filename", "imobflix.tar", "--stdin-from-command", "--", sys.executable, os.path.abspath(__file__), "stream")
    result = check(done)
    if result is None or result["missing"]:
        tell_what_is_missing(result, now, copies)
    else:
        say(f"backup finished: {datetime.datetime.now(BRASILIA):%d/%m/%Y %H:%M}" + (f" ({asked})" if is_asked else ""))
        if not last_complete(copies):
            email("A cópia de segurança está ligada", "Há uma cópia completa guardada.")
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
        def shown(copy):
            tags = copy.get("tags") or []
            return day_of(time_of(copy)) + ("" if COMPLETE in tags else " (incompleta)" if INCOMPLETE in tags else " (não conferida)")
        email("Resumo semanal do backup", "Últimas cópias, a mais nova no fim: " + ", ".join(map(shown, sorted(copies, key=time_of)[-7:])))
    # Empty deletes nothing. One dated ahead would expire all the others.
    if days := os.environ.get("BACKUP_KEEP_DAYS"):
        if ahead:
            raise Failed(f"{ahead} com data no futuro: nenhuma antiga foi apagada")
        if old := expired(copies, int(days)):
            with_lock("forget", *old)
        with_lock("prune", "--max-unused", "0")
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
