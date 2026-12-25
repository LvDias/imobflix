"""Run from the root of the repository: python3 -B .github/scripts/backup_service_test.py"""
import datetime
import http.server
import io
import os
import sys
import tarfile
import threading
import urllib.parse

sys.path.insert(0, "deploy/backup")
import backup  # noqa: E402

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
    return {"time": time, **({"tags": list(tags)} if tags else {})}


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

FILES = {"a/foto.webp": (b"photo", "image/webp"), "a/ação + 100%.pdf": (b"x" * 70_000, "application/pdf"), "a/empty": (b"", "text/plain"),
         **{f"many/{number:04}": (b"%d" % number, "image/jpeg") for number in range(25)}}
answers = {}


class Storage(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        path = urllib.parse.urlsplit(self.path)
        name = urllib.parse.unquote(path.path).removeprefix("/imobflix-private").removeprefix("/")
        if not name:
            start = int(dict(urllib.parse.parse_qsl(path.query)).get("continuation-token", "0"))
            names = sorted(FILES)[start:start + 10]
            more = start + 10 < len(FILES)
            body = ("<ListBucketResult xmlns='http://s3.amazonaws.com/doc/2006-03-01/'>"
                    + "".join(f"<Contents><Key>{one}</Key></Contents>" for one in names) + f"<IsTruncated>{str(more).lower()}</IsTruncated>"
                    + (f"<NextContinuationToken>{start + 10}</NextContinuationToken>" if more else "") + "</ListBucketResult>").encode()
            status, length, kind = 200, len(body), "application/xml"
        else:
            body, kind = FILES[name]
            status, length = answers.get(name, 200), len(body)
            if status == "cut":
                status, body = 200, body[:-1]
        self.send_response(status)
        self.send_header("Content-Length", str(length))
        self.send_header("Content-Type", kind)
        self.end_headers()
        self.wfile.write(body)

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
answers["a/foto.webp"] = 404
assert streamed() == {name: file for name, file in FILES.items() if name != "a/foto.webp"}
for case, answer, code in [("the storage fails", 500, 0), ("no permission", 403, 0), ("a file is cut", "cut", 0), ("the database fails", 200, 1)]:
    answers["a/foto.webp"] = answer
    try:
        streamed(code)
    except Exception:
        continue
    raise AssertionError(f"{case}: a copy like this must not exist")

shown = io.StringIO()
sys.stdout, screen = shown, sys.stdout
backup.say(" ".join(FULL.values()))
sys.stdout = screen
assert shown.getvalue() == " ".join("***" if name != "BACKUP_REPOSITORY" else value for name, value in FULL.items()) + "\n"
print("backup.py: every case is right")
