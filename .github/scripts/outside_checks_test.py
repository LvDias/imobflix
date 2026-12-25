"""python3 -B .github/scripts/outside_checks_test.py: an invented site, right once and then wrong in one thing at a time."""
import os
import subprocess
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from itertools import count

SCRIPT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "outside_checks.py")
PAGE = "script-src 'self' 'nonce-{call}'; img-src 'self' data: {files}; object-src 'none'"
CLOSED = "default-src 'none'; frame-ancestors 'none'"
RIGHT = {
    "GET /entrar": (200, {"Strict-Transport-Security": "max-age=31536000", "Content-Security-Policy": PAGE}),
    "GET /api/health": (200, {"Content-Security-Policy": CLOSED}),
    "POST /api/webhooks/evolution": (404, {}),
    "GET /imobflix-private/": (403, {}),
    "GET /rustfs/admin/v3/info": (404, {}),
}
HTTPS, POLICY = "Strict-Transport-Security", "Content-Security-Policy"
calls = count()
answers = dict(RIGHT)


class Invented(BaseHTTPRequestHandler):
    def answer(self):
        code, headers = answers.get(f"{self.command} {self.path}", (500, {}))
        self.send_response(code)
        for name, value in headers.items():
            self.send_header(name, value.format(call=next(calls), files=FILES, site=SITE))
        self.send_header("Content-Length", "0")
        self.end_headers()

    do_GET = do_POST = answer

    def log_message(self, *_):
        pass


def serve():
    server = ThreadingHTTPServer(("127.0.0.1", 0), Invented)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return f"http://127.0.0.1:{server.server_port}"


def run(site, files):
    """How many are ok, and the others. Nothing of an address may be in what everybody reads."""
    done = subprocess.run(
        [sys.executable, "-B", SCRIPT], env={"SITE": site, "FILES": files},
        text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
    )
    lines = done.stdout.splitlines()
    for part in ("127.0.0.1", "invented", "//", SITE.rsplit(":", 1)[1], FILES.rsplit(":", 1)[1], "Traceback"):
        assert part not in done.stdout, f"everybody would read {part}: {done.stdout}"
    failed = [line for line in lines if not line.startswith("ok: ")]
    assert all(line.startswith("::error::") for line in failed), done.stdout
    assert done.returncode == (1 if failed else 0), done.stdout
    return len(lines) - len(failed), failed


SITE, FILES = serve(), serve()
assert run(SITE, FILES) == (9, [])
assert run(f"{SITE}/", f"{FILES}/\n") == (9, []), "a final slash or an empty line in the secret"

seen = set()
for path, code, headers, line in [
    ("GET /entrar", 503, {}, "The sign-in page answers 200. It came: 503"),
    ("GET /entrar", 200, {HTTPS: None}, "The sign-in page asks for https. It came: no header"),
    ("GET /entrar", 200, {POLICY: PAGE.replace("{call}", "same")}, "Its policy has a nonce, another one on each call. It came: none, or repeated"),
    ("GET /entrar", 200, {POLICY: PAGE.replace("'nonce-{call}'", "")}, "Its policy has a nonce, another one on each call. It came: none, or repeated"),
    ("GET /entrar", 200, {POLICY: PAGE.replace("{files}", "{files}.invented")}, "Its policy has the address of the files. It came: another one, or none"),
    ("GET /api/health", 503, {}, "The API answers 200. It came: 503"),
    ("GET /api/health", 200, {POLICY: "default-src 'self'"}, "The policy of the API allows nothing. It came: another one, or none"),
    ("POST /api/webhooks/evolution", 401, {}, "The webhook is closed, 404. It came: 401"),
    ("GET /imobflix-private/", 200, {}, "The files are closed, 403. It came: 200"),
    ("GET /imobflix-private/", 307, {"Location": "{site}/invented"}, "The files are closed, 403. It came: 307"),
    ("GET /rustfs/admin/v3/info", 403, {}, "The administration of the files is closed, 404. It came: 403"),
]:
    sent = {name: value for name, value in {**RIGHT[path][1], **headers}.items() if value is not None}
    answers[path] = (code, sent)
    assert run(SITE, FILES) == (8, [f"::error::NOT ok: {line}"]), (line, run(SITE, FILES))
    answers[path] = RIGHT[path]
    seen.add(line.split(". It came")[0])
assert len(seen) == 9, "a line without a case that fails"

# The text of these errors has the address, or a part of it.
for site in ("http://127.0.0.1:1", "https://invented.invalid", "http://127.0.0.1:invented", "http://[invented", "invented", f"{SITE} invented", SITE.replace("http:", "https:")):
    passed, failed = run(site, FILES)
    assert passed == 2 and len(failed) == 7, (site, failed)

for site, files in (("", FILES), (SITE, ""), ("", "")):
    assert run(site, files)[0] == 0
print("Outside checks: each line fails alone, and no address is printed")
