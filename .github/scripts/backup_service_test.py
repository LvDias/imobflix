"""Run from the root of the repository: python3 -B .github/scripts/backup_service_test.py"""
import datetime
import hashlib
import http.server
import io
import json
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import threading
import types
import urllib.error
import urllib.parse

sys.path.insert(0, "deploy/backup")
import backup  # noqa: E402
import restore  # noqa: E402

FULL = {**{name: f"invented-{name}" for name in [*backup.NEEDED, "POSTGRES_BACKUP_PASSWORD"]},
        "BACKUP_REPOSITORY": "s3:https://s3.example.com/copies"}
assert backup.problems(FULL) == []
for name in FULL:
    assert backup.problems({**FULL, name: ""}) == [f"falta {name}"], name
for name, bad, good in [
    ("BACKUP_REPOSITORY", ["s3.example.com/copies", "/tmp/copies", "s3:https://s3.example.com"], ["s3:http://10.0.0.1:9000/copies"]),
    ("BACKUP_KEEP_DAYS", ["6", "0", "a", "-7", "7.5", "99999"], ["", "7", "16"]),
    ("BACKUP_NOW", ["a b", "a,b", "a" * 41], ["", "2026-12-25-a"]),
]:
    for value in bad:
        [said] = backup.problems({**FULL, name: value})
        assert said.startswith(name), (value, said)
    for value in good:
        assert backup.problems({**FULL, name: value}) == [], value

# The example of the documentation of AWS, "GET Bucket (List Objects)".
signature = backup.signed("https://examplebucket.s3.amazonaws.com/?max-keys=2&prefix=J", "AKIAIOSFODNN7EXAMPLE",
                          "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY", datetime.datetime(2013, 5, 24))["Authorization"]
assert signature.endswith("Signature=34b48302e7b5fa45bde8084f4b7868a86f0a534bc59db6670ed5711ef69dc6f7"), signature


def at(text):
    return datetime.datetime.fromisoformat(text)


def copy(time, *tags):
    return {"time": time, "hostname": "imobflix", **({"tags": list(tags)} if tags else {})}


TODAY, YESTERDAY = copy("2026-12-25T06:31:00.123456789Z"), copy("2026-12-24T06:31:00.123456789Z")
for case, now, copies, asked, expected in [
    ("the first of all", "2026-12-25T12:00:00Z", [], "", (True, False)),
    ("already made", "2026-12-25T12:00:00Z", [YESTERDAY, TODAY], "", (False, False)),
    ("missing", "2026-12-25T06:30:00Z", [YESTERDAY], "", (True, False)),
    ("before the hour, the one of yesterday is enough", "2026-12-25T06:29:59Z", [YESTERDAY], "", (False, False)),
    ("asked for", "2026-12-25T12:00:00Z", [TODAY], "v184", (False, True)),
    ("asked for once", "2026-12-25T12:00:00Z", [copy(TODAY["time"], "now-v184")], "v184", (False, False)),
    ("another one asked for", "2026-12-25T12:00:00Z", [copy(TODAY["time"], "now-v184")], "v185", (False, True)),
]:
    assert backup.what_to_do(at(now), copies, asked) == expected, case

ahead, other = copy("2099-01-01T00:00:00Z", "now-v185"), {**TODAY, "hostname": "another"}
assert backup.of_this_site([YESTERDAY, TODAY, ahead, other], at("2026-12-25T12:00:00Z")) == ([YESTERDAY, TODAY], 1)

# A week, with the container starting again: one copy a day, and one summary, on Monday.
os.environ.update(FULL)
kept, sent, did, broken, waited = [], [], [], {}, []


def fake_restic(command, *arguments, accept=()):
    did.append(command)
    if broken.get(command):
        broken[command] -= 1
        raise backup.Failed(f"restic {command}: 1")
    if command == "snapshots" and not did.count("init"):
        return types.SimpleNamespace(returncode=backup.NO_REPOSITORY, stdout="", stderr="")
    if command == "backup":
        tags = [arguments[place + 1] for place, one in enumerate(arguments) if one == "--tag"]
        kept.append(copy(moment.isoformat(), *tags))
    return types.SimpleNamespace(returncode=0, stdout=json.dumps(kept) if command == "snapshots" else "", stderr="")


real, screen = (backup.restic, backup.email, backup.time), sys.stdout
backup.time = types.SimpleNamespace(sleep=waited.append)
backup.restic, backup.email, sys.stdout = fake_restic, lambda subject, text: sent.append((subject, text)), io.StringIO()
# The code asks for the time again after the copy: it gets the one of the test.
backup.datetime = types.SimpleNamespace(datetime=type("Clock", (datetime.datetime,), {"now": classmethod(lambda cls, tz=None: moment.astimezone(tz))}),
                                        timezone=datetime.timezone, timedelta=datetime.timedelta)
# The first of all fails, and the next one is the one that tells that the backup is on.
moment, broken["backup"] = at("2026-12-20T12:00:00Z"), 3
try:
    backup.run(moment)
    raise AssertionError("a copy that failed three times did not fail")
except backup.Failed:
    assert (did.count("init"), kept, sent) == (1, [], []), (kept, sent)
waited.clear()
for day in range(21, 29):
    for hour in ("05:00", "06:30", "06:31", "12:00"):
        moment = at(f"2026-12-{day}T{hour}:00Z")
        backup.run(moment)
os.environ.update(BACKUP_NOW="v185", BACKUP_KEEP_DAYS="7")
for _ in range(2):
    backup.run(moment)
cleaned, mondays = did.count("forget"), list(sent)
# A copy that fails twice is made in the third time; one that fails three times is not, and says so.
sent.clear()
broken["backup"], os.environ["BACKUP_NOW"] = 2, "again"
backup.run(moment)
assert (kept[-1]["tags"], waited, sent) == (["now-again"], [180, 180], []), (kept[-1], waited, sent)
broken["backup"], os.environ["BACKUP_NOW"] = 3, "never"
try:
    backup.run(moment)
    raise AssertionError("a copy that failed three times did not fail")
except backup.Failed:
    assert kept[-1]["tags"] == ["now-again"]
# When only the clean-up fails, the copy was made, the summary goes out first, and the warning says it.
moment = at("2027-01-04T12:00:00Z")
broken["forget"], os.environ["BACKUP_NOW"] = 1, ""
backup.run(moment)
assert [subject for subject, _ in sent] == ["Resumo semanal do backup", "A cópia foi feita, a limpeza não"], sent
# With one dated ahead the day is copied all the same, and nothing old is taken out.
sent.clear()
moment = at("2027-01-05T12:00:00Z")
kept.append(copy("2099-01-01T00:00:00Z"))
made, before = did.count("backup"), did.count("forget")
backup.run(moment)
assert (did.count("backup") - made, did.count("forget") - before) == (1, 0)
assert [subject for subject, _ in sent] == ["A cópia foi feita, a limpeza não"], sent
(backup.restic, backup.email, backup.time), sys.stdout, backup.datetime = real, screen, datetime
kept, sent = kept[:10], mondays
del os.environ["BACKUP_NOW"], os.environ["BACKUP_KEEP_DAYS"]
assert [one["time"][8:16] for one in kept] == ["21T05:00", *(f"{day}T06:30" for day in range(21, 29)), "28T12:00"], kept
assert (did.count("init"), cleaned, kept[-1]["tags"]) == (1, 1, ["now-v185"])
assert [subject for subject, _ in sent] == ["A cópia de segurança está ligada", *["Resumo semanal do backup"] * 2], sent
assert sent[-1][1].endswith("22/12/2026, 23/12/2026, 24/12/2026, 25/12/2026, 26/12/2026, 27/12/2026, 28/12/2026"), sent

FILES = {"a/foto.webp": (b"photo", "image/webp"), "a/ação + 100%.pdf": (b"x" * 70_000, "application/pdf"), "a/empty": (b"", "text/plain"),
         **{f"many/{number:04}": (b"%d" % number, "image/jpeg") for number in range(25)}}
answers, erased = {}, set()


class Storage(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        path = urllib.parse.urlsplit(self.path)
        name = urllib.parse.unquote(path.path).removeprefix("/imobflix-private").removeprefix("/")
        if not name:
            # From the last name on, and not by position: what is erased in between moves no page.
            after = dict(urllib.parse.parse_qsl(path.query)).get("continuation-token", "")
            left = sorted(name for name in FILES.keys() - erased if name > after)
            names, more = left[:10], len(left) > 10
            body = ("<ListBucketResult xmlns='http://s3.amazonaws.com/doc/2006-03-01/'>"
                    + "".join(f"<Contents><Key>{one}</Key></Contents>" for one in names) + f"<IsTruncated>{str(more).lower()}</IsTruncated>"
                    + (f"<NextContinuationToken>{names[-1]}</NextContinuationToken>" if more else "") + "</ListBucketResult>").encode()
            status, length, kind = 200, len(body), "application/xml"
        else:
            body, kind = FILES[name]
            status, length = answers.get(name, 200), len(body)
            if status == "erased":
                erased.add(name)
                status = 404
            if status == "cut":
                status, body = 200, body[:-1]
        self.send_response(status)
        self.send_header("Content-Length", str(length))
        self.send_header("Content-Type", kind)
        self.end_headers()
        self.wfile.write(body)

    def do_PUT(self):
        content = self.rfile.read(int(self.headers["Content-Length"]))
        name = urllib.parse.unquote(self.path).removeprefix("/imobflix-private/")
        refused = answers.get(name, 200) != 200 or self.headers["x-amz-content-sha256"] != hashlib.sha256(content).hexdigest()
        if not refused:
            FILES[name] = content, self.headers["Content-Type"]
        self.send_response(500 if refused else 200)
        self.send_header("Content-Length", "0")
        self.end_headers()

    def log_message(self, *_):
        pass


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Storage)
threading.Thread(target=server.serve_forever, daemon=True).start()
os.environ.update(FULL, FILES_URL=f"http://127.0.0.1:{server.server_port}")
backup.PIECE = 1000
DUMP = bytes(range(256)) * 10


def streamed(code=0):
    out = io.BytesIO()
    backup.stream(out, [sys.executable, "-c", f"import sys; sys.stdout.buffer.write(bytes(range(256)) * 10); sys.exit({code})"])
    out.seek(0)
    with tarfile.open(fileobj=out) as tar:
        entries = [(entry.name, tar.extractfile(entry).read(), entry.pax_headers.get("SCHILY.xattr.user.mime_type")) for entry in tar]
    assert b"".join(content for name, content, _ in entries if name.startswith("database/")) == DUMP
    return {name.removeprefix("files/"): (content, kind) for name, content, kind in entries if name.startswith("files/")}


assert streamed() == FILES
# Erased while it copies, the last page included: the list of the end no longer has them.
gone = {"a/foto.webp", "many/0024"}
answers.update(dict.fromkeys(gone, "erased"))
sys.stderr, screen = io.StringIO(), sys.stderr
try:
    copied = streamed()
finally:
    sys.stderr, said = screen, sys.stderr.getvalue()
assert copied == {name: file for name, file in FILES.items() if name not in gone}
assert said == f"arquivos copiados: {len(FILES) - 2}; apagados durante a cópia: 2\n", said
erased.clear()


def stop_when_it_waits_for_the_next_day(seconds):
    if seconds:
        raise SystemExit


def restic_of_a_stream(command, *_, **__):
    if command == "backup":
        streamed()
    return types.SimpleNamespace(returncode=0, stdout="[]", stderr="")


# One erased and two that are still in the list: no copy, the e-mail, and only how many in the log.
answers.update({"a/ação + 100%.pdf": 404, "many/0024": 404})
kept_wait, backup.WAIT, sent = backup.WAIT, 0, []
real = backup.restic, backup.email, backup.time
backup.restic, backup.email = restic_of_a_stream, lambda subject, text: sent.append(subject)
backup.time = types.SimpleNamespace(sleep=stop_when_it_waits_for_the_next_day)
sys.stdout, screen = io.StringIO(), sys.stdout
try:
    backup.main()
except SystemExit:
    pass
finally:
    sys.stdout, said = screen, sys.stdout.getvalue()
(backup.restic, backup.email, backup.time), backup.WAIT = real, kept_wait
assert "ERRO: a cópia de segurança não foi feita. o armazenamento ainda lista 2 arquivos que não entrega" in said, said
assert sent == ["O backup falhou"] and "backup finished" not in said, (sent, said)
assert not [name for name in FILES if name in said], said
answers.clear()
erased.clear()
for case, answer, code in [("the storage fails", 500, 0), ("it is listed and not there", 404, 0), ("no permission", 403, 0), ("a file is cut", "cut", 0), ("the database fails", 200, 1)]:
    answers["a/foto.webp"] = answer
    try:
        streamed(code)
    except Exception:
        continue
    raise AssertionError(f"{case}: a copy like this must not exist")

# The way back: the copy becomes two files, and the files go to the storage.
answers.clear()
whole, copied = io.BytesIO(), dict(FILES)
backup.stream(whole, [sys.executable, "-c", "import sys; sys.stdout.buffer.write(bytes(range(256)) * 10)"])
root, folder = os.getcwd(), tempfile.mkdtemp()
os.chdir(folder)
os.environ.update(S3_ENDPOINT=os.environ["FILES_URL"], S3_ACCESS_KEY="invented", S3_SECRET_KEY="invented")


def take(content, code=0):
    with open("copy.tar", "wb") as file:
        file.write(content)
    program = f"import shutil, sys; shutil.copyfileobj(open('copy.tar', 'rb'), sys.stdout.buffer); sys.stdout.flush(); sys.exit({code})"
    restore.restic = lambda *_, **options: subprocess.Popen([sys.executable, "-c", program], **options)
    restore.get("latest")


def refuses(work, *arguments):
    try:
        work(*arguments)
    except (backup.Failed, urllib.error.URLError):
        return True
    return False


take(whole.getvalue())
with open("restored/imobflix.dump", "rb") as file:
    assert file.read() == DUMP
before = os.stat("restored/files.tar").st_mtime_ns
old = io.BytesIO()
tarfile.open(mode="w", fileobj=old).close()
for case, content, code in [("cut", whole.getvalue()[:50_000], 0), ("restic fails", whole.getvalue(), 1), ("empty", b"", 0), ("without a database", old.getvalue(), 0)]:
    assert refuses(take, content, code), case
    assert os.stat("restored/files.tar").st_mtime_ns == before, case
os.chdir("restored")
late = {"b/late": (b"sent after the copy", "text/plain"), "many/0001": (b"another", "image/png")}
FILES.clear()
FILES.update(late)
answers["many/0010"] = 500
assert refuses(restore.put)
answers.clear()
restore.put()
assert FILES == {**copied, **late}
# The ones of a list go back also over what is there, and only they.
FILES.clear()
FILES.update(late)
with open("list.txt", "w", encoding="utf-8") as file:
    file.write("many/0001\na/ação + 100%.pdf\nnot/there\n")
restore.put("list.txt")
assert FILES == {**late, **{name: copied[name] for name in ("many/0001", "a/ação + 100%.pdf")}}
open("list.txt", "w").close()
assert refuses(restore.put, "list.txt")
os.chdir(root)
shutil.rmtree(folder)

shown = io.StringIO()
sys.stdout, screen = shown, sys.stdout
backup.say(" ".join(FULL.values()))
sys.stdout = screen
assert shown.getvalue() == " ".join("***" if name != "BACKUP_REPOSITORY" else value for name, value in FULL.items()) + "\n"
print("backup.py and restore.py: every case is right")
