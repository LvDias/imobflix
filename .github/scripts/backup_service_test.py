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
import time
import types
import urllib.error
import urllib.parse
import urllib.request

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
    return {"id": time, "time": time, "hostname": "imobflix", **({"tags": list(tags)} if tags else {})}


TODAY, YESTERDAY = copy("2026-12-25T06:31:00.123456789Z", "complete"), copy("2026-12-24T06:31:00.123456789Z", "complete")
UNMARKED = copy(TODAY["time"], "now-v184")
for case, now, copies, asked, expected in [
    ("the first of all", "2026-12-25T12:00:00Z", [], "", (True, False)),
    ("already made", "2026-12-25T12:00:00Z", [YESTERDAY, TODAY], "", (False, False)),
    ("missing", "2026-12-25T06:30:00Z", [YESTERDAY], "", (True, False)),
    ("before the hour, the one of yesterday is enough", "2026-12-25T06:29:59Z", [YESTERDAY], "", (False, False)),
    ("asked for", "2026-12-25T12:00:00Z", [TODAY], "v184", (False, True)),
    ("asked for once", "2026-12-25T12:00:00Z", [copy(TODAY["time"], "now-v184", "complete")], "v184", (False, False)),
    ("another one asked for", "2026-12-25T12:00:00Z", [copy(TODAY["time"], "now-v184", "complete")], "v185", (False, True)),
    ("the one of the day has no mark", "2026-12-25T12:00:00Z", [YESTERDAY, UNMARKED], "", (True, False)),
    ("the one of the word has no mark", "2026-12-25T12:00:00Z", [TODAY, UNMARKED], "v184", (False, True)),
    ("an incomplete one is not repeated", "2026-12-25T12:00:00Z", [copy(TODAY["time"], "now-v184", "incomplete")], "v184", (False, False)),
    ("yesterday without a mark, none today", "2026-12-25T12:00:00Z", [copy(YESTERDAY["time"])], "", (True, False)),
]:
    assert backup.what_to_do(at(now), copies, asked) == expected, case

ahead, other = copy("2099-01-01T00:00:00Z", "now-v185"), {**TODAY, "hostname": "another"}
assert backup.of_this_site([YESTERDAY, TODAY, ahead, other], at("2026-12-25T12:00:00Z")) == ([YESTERDAY, TODAY], 1)

# What expires. The days count from the newest copy.
def left(days, *copies):
    gone = backup.expired(list(copies), days)
    return [one["id"][:10] for one in copies if one["id"] not in gone]


def of_day(day, tag="incomplete"):
    return copy(f"2026-12-{day:02}T06:30:00Z", tag)


assert left(7, *(of_day(day, "complete") for day in range(1, 12))) == [f"2026-12-{day:02}" for day in range(4, 12)]
# While files are missing, only the last complete one waits, and not forever.
assert left(7, of_day(1, "complete"), of_day(2, "complete"), of_day(3), of_day(20), of_day(23)) == ["2026-12-02", "2026-12-20", "2026-12-23"]
assert left(7, of_day(2, "complete"), of_day(24)) == ["2026-12-24"]
assert left(7, of_day(2), of_day(24)) == ["2026-12-24"]

# A week, with the container starting again: one copy a day, and one summary, on Monday.
os.environ.update(FULL)
kept, sent, did, broken, waited, forgotten = [], [], [], {}, [], []
# What the copy says of itself, as restic passes it on.
FOUND = {"cited": 1240, "missing": {}}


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
        said = f"subprocess python3: conferência: {json.dumps(FOUND)}\n" if FOUND else "não deu para conferir: Failed\n"
        return types.SimpleNamespace(returncode=0, stdout="snapshot 1a2b3c4d saved\n", stderr=said)
    if command == "tag":
        assert (arguments[0], arguments[2]) == ("--add", "1a2b3c4d"), arguments
        kept[-1].setdefault("tags", []).append(arguments[1])
    if command == "forget":
        forgotten.extend(arguments)
    return types.SimpleNamespace(returncode=0, stdout=json.dumps(kept) if command == "snapshots" else "", stderr="")


real, screen = (backup.restic, backup.email, backup.time), sys.stdout
backup.time = types.SimpleNamespace(sleep=waited.append)
backup.restic, backup.email, sys.stdout = fake_restic, lambda subject, text, once=None: sent.append((subject, text)), io.StringIO()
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
cleaned, mondays = did.count("prune"), list(sent)
assert [one[:16] for one in forgotten] == ["2026-12-21T05:00", "2026-12-21T06:30"], forgotten
# A copy that fails twice is made in the third time; one that fails three times is not, and says so.
sent.clear()
broken["backup"], os.environ["BACKUP_NOW"] = 2, "again"
backup.run(moment)
assert (kept[-1]["tags"], waited, sent) == (["now-again", "complete"], [180, 180], []), (kept[-1], waited, sent)
broken["backup"], os.environ["BACKUP_NOW"] = 3, "never"
try:
    backup.run(moment)
    raise AssertionError("a copy that failed three times did not fail")
except backup.Failed:
    assert kept[-1]["tags"] == ["now-again", "complete"]
# When only the clean-up fails, the copy was made, the summary goes out first, and the warning says it.
moment = at("2027-01-04T12:00:00Z")
broken["prune"], os.environ["BACKUP_NOW"] = 1, ""
backup.run(moment)
assert [subject for subject, _ in sent] == ["Resumo semanal do backup", "A cópia foi feita, a limpeza não"], sent
# With one dated ahead the day is copied all the same, and nothing old is taken out.
sent.clear()
moment = at("2027-01-05T12:00:00Z")
kept.append(copy("2099-01-01T00:00:00Z"))
made, before = did.count("backup"), did.count("prune")
backup.run(moment)
assert (did.count("backup") - made, did.count("prune") - before) == (1, 0)
assert [subject for subject, _ in sent] == ["A cópia foi feita, a limpeza não"], sent
whole = kept[:10]
# Files are missing: the copy is made and marked, it is never called finished, and the e-mail says until when they can come back.
missed = {"cited": 1240, "missing": {"documento de cliente": 2, "foto": 1}}


def run_alone(when, found, *copies, **values):
    """One round over these copies: the marks of the new one, the only e-mail, and the log."""
    global FOUND, moment
    kept[:], FOUND, moment = copies, found, at(when)
    sent.clear(), forgotten.clear()
    os.environ.update({"BACKUP_KEEP_DAYS": "", "BACKUP_NOW": "", **values})
    sys.stdout = io.StringIO()
    backup.run(moment)
    [(subject, text)] = sent
    return kept[-1].get("tags"), subject, text, sys.stdout.getvalue()


good = copy("2026-12-28T06:30:00Z", "complete")
tags, subject, text, said = run_alone("2026-12-29T12:00:00Z", missed, good, BACKUP_KEEP_DAYS="16", BACKUP_NOW="word")
assert (tags, subject) == (["now-word", "incomplete"], "Cópia incompleta: faltam arquivos"), (tags, subject)
assert "Faltam 3 de 1.240 arquivos:\n- documento de cliente: 2\n- foto: 1\n" in text, text
assert "A última cópia completa, de 28/12/2026, será apagada em 27/01/2027." in text, text
assert "ERRO: cópia incompleta, faltam 3 de 1.240 arquivos" in said and "backup finished" not in said, said
# The word was used: it does not ask again.
assert backup.what_to_do(moment, kept, "word") == (False, False)
assert "A última cópia completa é de 28/12/2026." in run_alone("2026-12-29T12:00:00Z", missed, good)[2]
for none in [(), (copy("2026-12-28T06:30:00Z", "incomplete"),), (copy("2026-11-01T06:30:00Z", "complete"),)]:
    text = run_alone("2026-12-29T12:00:00Z", missed, *none, BACKUP_KEEP_DAYS="16")[2]
    assert "Não há nenhuma cópia completa guardada." in text, (none, text)
assert forgotten == ["2026-11-01T06:30:00Z"], forgotten
# Nobody could check: the copy stays, without a mark, and does not pass for a good one.
tags, subject, text, said = run_alone("2026-12-29T12:00:00Z", None, good)
assert (tags, subject) == (None, "Cópia não conferida") and "28/12/2026" in text, (tags, subject, text)
assert "ERRO: cópia guardada, mas não conferida" in said and "backup finished" not in said, said
# The same when it is good and the mark fails; when it misses files, it says so.
broken["tag"] = 2
assert run_alone("2026-12-29T12:00:00Z", {"cited": 1, "missing": {}}, good)[1] == "Cópia não conferida"
assert run_alone("2026-12-29T12:00:00Z", missed, good)[1] == "Cópia incompleta: faltam arquivos"
# Three of the day without a mark: no other is made until the next day, and it says so. With a word, three of that word.
marks = [copy(f"2026-12-29T{hour:02}:00:00Z", "now-word") for hour in (7, 8, 9)]
for case, copies, word, is_made in [
    ("two of today", marks[:2], "", True), ("three of today", marks, "", False), ("three of yesterday", [copy("2026-12-28T12:00:00Z")] * 3, "", True),
    ("three of the word", [copy("2026-12-29T06:30:00Z", "complete"), *marks], "word", False), ("another word", marks, "new", True),
]:
    made, sys.stdout = did.count("backup"), io.StringIO()
    kept[:], FOUND, moment, os.environ["BACKUP_NOW"] = [good, *copies], {"cited": 1, "missing": {}}, at("2026-12-29T12:00:00Z"), word
    sent.clear()
    backup.run(moment)
    assert did.count("backup") - made == is_made, case
    assert [subject for subject, _ in sent] == ([] if is_made else ["Cópia não conferida"]), (case, sent)
    assert ("cópias sem marca" in sys.stdout.getvalue()) != is_made, case
os.environ["BACKUP_NOW"] = ""
# On Monday, the e-mail says which copies are not good.
kept[:], FOUND, moment = [good, copy("2026-12-29T06:30:00Z", "incomplete"), copy("2026-12-30T06:30:00Z")], {"cited": 1, "missing": {}}, at("2027-01-04T12:00:00Z")
sent.clear()
backup.run(moment)
assert sent[-1][1].endswith("28/12/2026, 29/12/2026 (incompleta), 30/12/2026 (não conferida), 04/01/2027"), sent
(backup.restic, backup.email, backup.time), sys.stdout, backup.datetime = real, screen, datetime
kept, sent = whole, mondays
del os.environ["BACKUP_NOW"], os.environ["BACKUP_KEEP_DAYS"]
assert [one["time"][8:16] for one in kept] == ["21T05:00", *(f"{day}T06:30" for day in range(21, 29)), "28T12:00"], kept
assert (did.count("init"), cleaned, kept[-1]["tags"]) == (1, 1, ["now-v185", "complete"])
assert [subject for subject, _ in sent] == ["A cópia de segurança está ligada", *["Resumo semanal do backup"] * 2], sent
assert sent[-1][1].endswith("22/12/2026, 23/12/2026, 24/12/2026, 25/12/2026, 26/12/2026, 27/12/2026, 28/12/2026"), sent

FILES = {"a/foto.webp": (b"photo", "image/webp"), "a/ação + 100%.pdf": (b"x" * 70_000, "application/pdf"), "a/empty": (b"", "text/plain"),
         **{f"many/{number:04}": (b"%d" % number, "image/jpeg") for number in range(25)}}
answers, erased = {}, set()


class Storage(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        path = urllib.parse.urlsplit(self.path)
        name = urllib.parse.unquote(path.path).removeprefix("/imobflix-private").removeprefix("/")
        is_stalled = False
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
            if status == "busy":
                status, answers[name] = 503, 200
            is_stalled = status == "stalls"
            if is_stalled:
                status = "cut"
            if status == "cut once":
                status, answers[name] = "cut", 200
            if status == "the network falls":
                status = "cut"
                answers.update(dict.fromkeys(FILES, "cut"))
            if status == "cut":
                status, body = 200, body[:-1]
        self.send_response(status)
        self.send_header("Content-Length", str(length))
        self.send_header("Content-Type", kind)
        self.end_headers()
        self.wfile.write(body)
        if is_stalled:
            self.wfile.flush()
            time.sleep(4 * backup.SILENCE)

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
backup.PIECE, backup.SECOND_LOOK, checked = 1000, 0, []
DUMP = bytes(range(256)) * 10


def who(path):
    return f"documento de cliente; conta 1; cliente {path.encode().hex()[:8]}"


def all_cited():
    return {name: who(name) for name in FILES.keys() - erased}


def streamed(code=0, cited=all_cited):
    out = io.BytesIO()
    backup.stream(out, [sys.executable, "-c", f"import sys; sys.stdout.buffer.write(bytes(range(256)) * 10); sys.exit({code})"], cited)
    out.seek(0)
    with tarfile.open(fileobj=out) as tar:
        entries = [(entry.name, tar.extractfile(entry).read(), entry.pax_headers.get("SCHILY.xattr.user.mime_type")) for entry in tar]
    assert b"".join(content for name, content, _ in entries if name.startswith("database/")) == DUMP
    checked[:] = [content.decode() for name, content, _ in entries if name == "check/missing.txt"]
    return {name.removeprefix("files/"): (content, kind) for name, content, kind in entries if name.startswith("files/")}


assert (streamed(), checked) == (FILES, [""])
# The customers and deals of an account in one file live for a day, and only in the server: the database does not cite it.
without = dict(FILES)
FILES["a/account-exports/1.zip"] = (b"everything", "application/zip")
assert (streamed(cited=lambda: dict.fromkeys(without, "arquivo; 1")), checked) == (without, [""])
del FILES["a/account-exports/1.zip"]
# Erased while it copies, the last page included: the database no longer mentions them.
gone = {"a/foto.webp", "many/0024"}
answers.update(dict.fromkeys(gone, "erased"))
sys.stderr, screen = io.StringIO(), sys.stderr
try:
    copied = streamed()
finally:
    sys.stderr, said = screen, sys.stderr.getvalue()
assert copied == {name: file for name, file in FILES.items() if name not in gone}
assert said == (f"arquivos copiados: {len(FILES) - 2}; listados e não entregues: 2\n"
                f'conferência: {{"cited": {len(FILES)}, "missing": {{}}}}\n'), said
assert checked == [""], checked
erased.clear()


def stop_when_it_waits_for_the_next_day(seconds):
    if seconds:
        raise SystemExit


def restic_of_a_stream(command, *_, **__):
    if command != "backup":
        return types.SimpleNamespace(returncode=0, stdout="[]", stderr="")
    sys.stderr, screen = io.StringIO(), sys.stderr
    try:
        streamed()
    finally:
        sys.stderr, said = screen, sys.stderr.getvalue()
    print(said)
    return types.SimpleNamespace(returncode=0, stdout="snapshot 1a2b3c4d saved", stderr=said)


# Busy once, it is copied at the end.
answers.clear()
answers["a/foto.webp"] = "busy"
assert (streamed(), checked) == (FILES, [""])
answers.clear()
# So is one that the network cut, and nothing of its first half is in the copy.
answers.update({"a/ação + 100%.pdf": "cut once", "many/0003": "cut once"})
assert (streamed(), checked) == (FILES, [""])
answers.clear()
# Cut again at the end: no piece of it is in the copy, so the way back cannot take a piece for the file.
answers["a/ação + 100%.pdf"] = "cut"
assert streamed() == {name: file for name, file in FILES.items() if name != "a/ação + 100%.pdf"}
assert checked == ["a/ação + 100%.pdf\n"], checked
answers.clear()
# One that stalls is missing as well.
kept_silence, backup.SILENCE = backup.SILENCE, 0.1
answers["a/foto.webp"] = "stalls"
assert streamed() == {name: file for name, file in FILES.items() if name != "a/foto.webp"}
assert checked == ["a/foto.webp\n"], checked
answers.clear()
# Ten of them are not: the copy is undone at the tenth, and the ones after it are not even asked for.
answers.update({f"many/{number:04}": "stalls" for number in range(9)})
streamed()
assert len(checked[0].split()) == 9, checked
asked, real_get = [], backup.get
backup.get = lambda path, query=(): asked.append(path) or real_get(path, query)
answers.update({f"many/{number:04}": "stalls" for number in range(25)})
try:
    streamed()
except backup.Failed as failed:
    assert "parou de responder" in str(failed), failed
else:
    raise AssertionError("a storage that stalls must not make the copy wait for every file")
backup.get, backup.SILENCE = real_get, kept_silence
assert asked[-1].endswith("/many/0009"), asked
answers.clear()
# Every file damaged: the storage still answers the list, and the database is worth keeping.
answers.update(dict.fromkeys(FILES.keys() - {"a/empty"}, "cut"))
kept_empty = FILES.pop("a/empty")
assert (streamed(), checked) == ({}, ["".join(f"{name}\n" for name in sorted(FILES))])
FILES["a/empty"] = kept_empty
answers.clear()

# Three that the database still mentions, one with the content lost and one damaged in the middle, which would undo every
# copy of every day if it were taken for a failure: the copy, the e-mail, and the log only with ids.
answers.update({"a/ação + 100%.pdf": 404, "many/0003": "cut", "many/0024": 503})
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
assert f"ERRO: cópia incompleta, faltam 3 de {len(FILES)} arquivos" in said, said
# On a Monday the summary of the week goes too.
assert [subject for subject in sent if subject != "Resumo semanal do backup"] == ["Cópia incompleta: faltam arquivos"], sent
assert "backup finished" not in said, said
assert all(f"falta: {who(name)}" in said for name in ("a/ação + 100%.pdf", "many/0003", "many/0024")), said
assert not [name for name in FILES if name in said], said
assert checked == ["a/ação + 100%.pdf\nmany/0003\nmany/0024\n"], checked
answers.clear()
erased.clear()


def looks(*answers):
    """What the database mentions each time it is asked."""
    left = list(answers)

    def look():
        answer = left.pop(0)
        if isinstance(answer, Exception):
            raise answer
        return dict.fromkeys(answer, "foto; conta 1; imóvel 2")
    return look


for case, cited, missing in [
    ("sent during the copy", looks({"a/empty"}, {"a/empty", "late"}), [""]),
    ("lost with the list of the storage too", looks({"a/empty", "lost"}, {"lost"}, {"lost"}), ["lost\n"]),
    ("erased during the copy", looks({"was"}, set()), [""]),
    ("the file goes a moment before the row", looks({"was"}, {"was"}, set()), [""]),
    ("the list fails", looks(ValueError("invented")), []),
    ("the database does not answer at the end", looks({"was"}, ValueError("invented")), []),
]:
    sys.stderr, screen = io.StringIO(), sys.stderr
    try:
        copied = streamed(cited=cited)
    finally:
        sys.stderr, said = screen, sys.stderr.getvalue()
    assert (copied, checked) == (FILES, missing), (case, checked)
    assert ("conferência: " in said, "não deu para conferir" in said) == (bool(missing), not missing), (case, said)

for case, answer, code in [("the storage fails", 500, 0), ("no permission", 403, 0), ("the network falls", "the network falls", 0), ("the database fails", 200, 1)]:
    answers["a/foto.webp"] = answer
    try:
        streamed(code)
    except Exception:
        continue
    raise AssertionError(f"{case}: a copy like this must not exist")

# The way back: the copy becomes two files, and the files go to the storage.
answers.clear()
whole, copied = io.BytesIO(), dict(FILES)
WRITE = [sys.executable, "-c", "import sys; sys.stdout.buffer.write(bytes(range(256)) * 10)"]
backup.stream(whole, WRITE, all_cited)
without, unchecked = io.BytesIO(), io.BytesIO()
backup.stream(without, WRITE, lambda: {**all_cited(), "b/lost": who("b/lost")})
backup.stream(unchecked, WRITE, looks(ValueError("invented")))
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


def said_by(work, *arguments):
    sys.stdout, screen = io.StringIO(), sys.stdout
    try:
        work(*arguments)
        return sys.stdout.getvalue()
    finally:
        sys.stdout = screen


assert "não foi conferida" in said_by(take, unchecked.getvalue())
assert "faltam 1 arquivos nesta cópia" in said_by(take, without.getvalue())
assert "ATENÇÃO" not in said_by(take, whole.getvalue())
# The list of the copy that misses it is still there, to look for it in this one.
with open("restored/missing.txt", encoding="utf-8") as file:
    assert file.read() == "b/lost\n"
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

# One e-mail a day, however many times the service starts.
asked, real = [], urllib.request.urlopen
os.environ.update(EMAIL_FROM="a@example.com", ALERT_EMAIL="b@example.com")
urllib.request.urlopen = lambda request, timeout: asked.append(request.get_header("Idempotency-key")) or io.BytesIO()
backup.email("a", "b", "word")
backup.email("a", "b")
urllib.request.urlopen = real
assert asked == ["word", None], asked

shown = io.StringIO()
sys.stdout, screen = shown, sys.stdout
backup.say(" ".join(FULL.values()))
sys.stdout = screen
assert shown.getvalue() == " ".join("***" if name != "BACKUP_REPOSITORY" else value for name, value in FULL.items()) + "\n"
print("backup.py and restore.py: every case is right")
