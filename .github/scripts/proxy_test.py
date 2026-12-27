"""Run from the root of the repository, with Docker and ports 3000 and 8080 free: python3 -B .github/scripts/proxy_test.py

The Caddy and the Caddyfile of production, in front of an API that closes a connection as soon as it is used again.
The real one does it only in the instant after an answer that did not read the whole body.
The site gets one connection for each request too: one left open would hold its stop.
And a deploy with another Caddyfile creates the container again: without that, the old one goes on.
"""
import hashlib
import json
import os
import socket
import subprocess
import tempfile
import threading
import time
from http.client import HTTPConnection

COMPOSE, CADDYFILE = "deploy/compose.prod.yml", "deploy/Caddyfile"
LOST = "/api/lost"
SECRET = "Pessoa-Inventada"
received, visitors = [], []


def docker(*args, stderr=subprocess.PIPE):
    # What docker says while it brings the image goes to stderr, and the logs of Caddy too.
    done = subprocess.run(["docker", *args], stdout=subprocess.PIPE, stderr=stderr, text=True)
    assert done.returncode == 0, done.stderr or done.stdout
    return done.stdout


def answer(connection):
    with connection, connection.makefile("rb") as sent:
        line = sent.readline().decode()
        if not line:
            return
        headers = {}
        while (header := sent.readline().decode().strip()):
            name, value = header.split(":", 1)
            headers[name.lower()] = value.strip()
        sent.read(int(headers.get("content-length", 0)))
        received.append((line, headers.get("connection")))
        visitors.append(headers.get("x-forwarded-for"))
        if LOST in line:
            return
        connection.sendall(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
        if headers.get("connection", "").lower() != "close":
            sent.read(1)  # what comes next on this connection is never answered


def serve(listener):
    while True:
        connection, _ = listener.accept()
        threading.Thread(target=answer, args=(connection,), daemon=True).start()


def ask(port, method, path, headers=None):
    connection = HTTPConnection("127.0.0.1", port, timeout=10)
    try:
        connection.request(method, path, body=b"{}" if method == "POST" else None, headers=headers or {})
        return connection.getresponse().status
    finally:
        connection.close()


def wait_for(port):
    for _ in range(100):
        try:
            return ask(port, "GET", "/api/health")
        except OSError:
            time.sleep(0.1)
    raise AssertionError("Caddy did not start")


def sha256(content):
    return hashlib.sha256(content).hexdigest()


def container_after_deploy(folder, service):
    with open(os.path.join(folder, "compose.json"), "w", encoding="utf-8") as file:
        json.dump({"name": "caddyfile-test", "services": {"caddy": service}}, file)
    compose = ["compose", "--project-directory", folder, "--file", file.name]
    docker(*compose, "up", "--detach")
    return docker(*compose, "ps", "--quiet", "caddy").strip()


def check_deploys(service, content):
    """A new Caddyfile is only read when its sum changes too."""
    service = {key: value for key, value in service.items() if key not in ("depends_on", "networks")}
    with tempfile.TemporaryDirectory() as folder:
        path = os.path.join(folder, "Caddyfile")
        service["volumes"] = [f"{path}:/etc/caddy/Caddyfile:ro"]
        try:
            ids = []
            for text, summed in [(content, content), (content + b"# new\n", content), (content + b"# new\n",) * 2]:
                with open(path, "wb") as file:
                    file.write(text)
                service["environment"]["CADDYFILE_SHA256"] = sha256(summed)
                ids.append(container_after_deploy(folder, service))
            assert ids[0] == ids[1], "the container is created again without the sum: is it still needed?"
            assert ids[1] != ids[2], "another sum did not create the container again"
            assert docker("exec", ids[2], "cat", "/etc/caddy/Caddyfile").endswith("# new\n")
        finally:
            docker("compose", "--project-name", "caddyfile-test", "down", "--timeout", "1")


config = docker("compose", "--file", COMPOSE, "config", "--no-interpolate", "--no-env-resolution", "--format", "json")
service = json.loads(config)["services"]["imobflix-caddy"]
image = service["image"]
with open(CADDYFILE, "rb") as file:
    caddyfile = file.read()
expected = sha256(caddyfile)
if service["environment"].get("CADDYFILE_SHA256") != expected:
    raise SystemExit(
        f"::error file={COMPOSE}::{CADDYFILE} changed, and the Caddy on the air would go on with the old one. "
        f"In imobflix-caddy, write CADDYFILE_SHA256: {expected}"
    )
check_deploys(service, caddyfile)

for upstream in (3000, 8080):
    threading.Thread(target=serve, args=(socket.create_server(("0.0.0.0", upstream)),), daemon=True).start()
caddy = docker(
    "run", "--detach", "--publish", "127.0.0.1::80", "--add-host", "imobflix-api:host-gateway",
    "--add-host", "imobflix-web:host-gateway",
    "--volume", f"{os.path.abspath(CADDYFILE)}:/etc/caddy/Caddyfile:ro", image,
).strip()
try:
    port = int(docker("port", caddy, "80/tcp").split()[0].rsplit(":", 1)[1])
    assert wait_for(port) == 200
    received.clear()

    statuses = [ask(port, "POST", "/api/sign-ups") for _ in range(5)]
    assert statuses == [200] * 5, statuses
    assert len(received) == 5, received

    received.clear()
    assert ask(port, "GET", "/entrar") == 200
    assert received == [("GET /entrar HTTP/1.1\r\n", "close")], f"Caddy keeps the connection to the site open: {received}"

    received.clear()
    assert ask(port, "POST", f"{LOST}?text={SECRET}") == 502
    assert len(received) == 1, "a POST that may have been saved was sent again"

    # As EasyPanel sends it, with the last address its own finding: what the visitor wrote before it is not believed.
    visitors.clear()
    for path in ("/api/health", "/corretor/ana-inventada"):
        for sent in ("203.0.113.7", "198.51.100.9, 203.0.113.8"):
            assert ask(port, "GET", path, {"X-Forwarded-For": sent}) == 200
    assert visitors == ["203.0.113.7", "203.0.113.8"] * 2, visitors

    log = docker("logs", caddy, stderr=subprocess.STDOUT)
    lines = [json.loads(line) for line in log.splitlines() if '"http.log.error' in line]
    assert [line["status"] for line in lines] == [502], log
    assert "request" not in lines[0] and SECRET not in log, log
finally:
    docker("rm", "--force", caddy)
print("Caddy: no connection to the site stays open, no POST meets a closed one, none is sent twice, a 502 says why, the API and the site get only the address of the visitor, and a new Caddyfile is read")
