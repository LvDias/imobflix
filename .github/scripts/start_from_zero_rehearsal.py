"""Starts from zero as part 2 of next-deploy.md says, on a machine that is thrown away: start_from_zero_rehearsal.py, as root.

A test environment is on the air, with an account, a file, a WhatsApp instance and a backup on. Next to it are the four former
volumes of the project and volumes with the same names of two other projects. The guide is followed twice: the first time a
stranger signs up before the sign-ups are closed, and the guide says to start again. At the end only the owner is in, with
other secrets, nothing of before works or is stored, and every volume next to it has the same bytes.

The commands come out of the guides when this runs, and one that part 2 gains or changes fails here. `--check` only looks for
them. The site, the API, the database, the storage and Evolution are the ones of production, with APP_ENV=production. Resend
and Meta are a server of this file, which also says with which key each message came. All the data is invented.

NOT PROVED here: what EasyPanel removes when it destroys a service (here it is `docker compose down`, and a container is left on
purpose), its domains (here they are the ports of Caddy, which only exist after the WhatsApp instance), its certificates, its
proxy and the addresses of the visitors, that Resend and Meta accept the real keys and deliver, `baileys` and its QR code, the
backup turned on again (the other rehearsals do it), and the pages, of which only `/entrar` is asked for: the sign-up is by the API.
"""
import hashlib
import http.client
import json
import os
import re
import secrets
import ssl
import subprocess
import sys
import threading
import time
import urllib.parse
import uuid
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import restore_rehearsal as rehearsal
from restore_rehearsal import CHECK, DEPLOY, ROOT, WORK, Person, Terminal, bucket, container, expect, expect_that, new_cpf, pdf, psql, shell

NEXT, INSTANCE_SERVICE = "docs/ops/next-deploy.md", "imobflix-evolution-instance"
ZERO, INSTANCE = "2. Before real data", "3. Deploy and create the WhatsApp instance"
rehearsal.GUIDES[NEXT] = rehearsal.sections(NEXT)
rehearsal.INLINE[NEXT, ZERO] = ["docker volume rm <name>", "docker stop <name>", "docker rm <name>"]
BACKUP_OFF, CONTAINERS = "mv /opt/imobflix-backup", "docker ps -a --filter"
VOLUMES, WHO = "docker volume ls --filter", "SELECT email, created_at"
USED = {
    (NEXT, ZERO): [BACKUP_OFF, CONTAINERS, VOLUMES, WHO],
    (DEPLOY, INSTANCE): ["settings in force"],
    (DEPLOY, CHECK): ["AS rewrites_audit", "evolution-instances-2 postgres-data"],
}

SITE, FILES = "https://app.example.com", "https://files.example.com"
PORTS = {"app.example.com": 3400, "files.example.com": 9000}
NAMES = ("postgres-data", "rustfs-data", "evolution-postgres-data", "evolution-instances")
OURS = {f"imobflix_{name}-2" for name in NAMES}
FORMER = {f"imobflix_{name}" for name in NAMES}
OF_OTHERS = {f"{project}_{name}-2" for project in ("other", "imobflix-two") for name in NAMES}
CRON = "/etc/cron.d/imobflix-backup"


def check_guides():
    for (guide, title), parts in USED.items():
        for part in parts:
            rehearsal.command_of(guide, title, part)
    for part in rehearsal.INLINE[NEXT, ZERO]:
        rehearsal.command_of(NEXT, ZERO, part)
    for command in rehearsal.GUIDES[NEXT][ZERO][1]:
        if sum(part in command for part in USED[NEXT, ZERO]) != 1:
            sys.exit(f"{NEXT}, {ZERO}: this rehearsal does not know the command:\n{command}")


def send(url, method="GET", body=None, headers=None):
    """What the proxy of EasyPanel sends to Caddy, after it opened the https."""
    address = urllib.parse.urlsplit(url)
    connection = http.client.HTTPConnection("127.0.0.1", PORTS[address.netloc], timeout=90)
    try:
        path = address.path + (f"?{address.query}" if address.query else "")
        connection.request(method, path, body, {"Host": address.netloc, "X-Forwarded-Proto": "https", **(headers or {})})
        response = connection.getresponse()
        return response.status, response.headers, response.read()
    finally:
        connection.close()


MESSAGES = []


class Outside(BaseHTTPRequestHandler):
    """Resend, and Meta."""

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"] or 0)) or "{}")
        key = (self.headers["Authorization"] or "").removeprefix("Bearer ")
        if self.path == "/emails":
            MESSAGES.append({"key": key, "to": body["to"][0], "subject": body["subject"], "text": body["text"]})
            return self.answer({"id": str(uuid.uuid4())})
        if self.path.endswith("/messages") and "template" in body:
            text = json.dumps(body["template"]["components"])
            MESSAGES.append({"key": key, "to": body["to"], "subject": "WhatsApp", "text": text})
            sent = {"input": body["to"], "wa_id": body["to"]}
            return self.answer({"messaging_product": "whatsapp", "contacts": [sent], "messages": [{"id": f"wamid.{uuid.uuid4().hex}"}]})
        print(f"outside: nothing is known of POST {self.path}", flush=True)
        self.answer({})

    def do_GET(self):
        print(f"outside: nothing is known of GET {self.path}", flush=True)
        self.answer({})

    def answer(self, content):
        content = json.dumps(content).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(content)))
        self.end_headers()
        self.wfile.write(content)

    def log_message(self, *_):
        pass


def start_the_outside():
    def openssl(*arguments):
        shell("openssl", *arguments, cwd=WORK)

    with open(f"{WORK}/ca.cnf", "w", encoding="utf-8") as file:
        file.write("[req]\ndistinguished_name=name\nx509_extensions=ca\n[name]\n[ca]\nbasicConstraints=critical,CA:TRUE\n"
                   "keyUsage=critical,keyCertSign\nsubjectKeyIdentifier=hash\n")
    openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-subj", "/CN=Rehearsal", "-config", "ca.cnf",
            "-keyout", "ca.key", "-out", "ca.pem")
    openssl("req", "-newkey", "rsa:2048", "-nodes", "-subj", "/CN=api.resend.com", "-keyout", "resend.key", "-out", "resend.csr")
    with open(f"{WORK}/resend.ext", "w", encoding="utf-8") as file:
        file.write("subjectAltName=DNS:api.resend.com\nextendedKeyUsage=serverAuth\nauthorityKeyIdentifier=keyid\n")
    openssl("x509", "-req", "-days", "2", "-in", "resend.csr", "-CA", "ca.pem", "-CAkey", "ca.key", "-CAcreateserial",
            "-extfile", "resend.ext", "-out", "resend.pem")
    os.chmod(f"{WORK}/ca.pem", 0o644)
    # Some runners already have something on 443 or 8081: each server takes a free port, and what the containers send is taken to it.
    resend, meta = (ThreadingHTTPServer(("0.0.0.0", 0), Outside) for _ in range(2))
    for port, server in ((443, resend), (8081, meta)):
        shell("iptables", "-w", "-t", "nat", "-I", "PREROUTING", "-p", "tcp", "-m", "addrtype", "--dst-type", "LOCAL", "--dport", str(port),
              "-j", "REDIRECT", "--to-ports", str(server.server_port))
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(f"{WORK}/resend.pem", f"{WORK}/resend.key")
    resend.socket = context.wrap_socket(resend.socket, server_side=True)
    for server in (resend, meta):
        threading.Thread(target=server.serve_forever, daemon=True).start()


def code_sent(to, subject):
    """In the place of the one that reads Mailpit."""
    by_whatsapp = to.endswith("@whatsapp.localhost")
    for _ in range(120):
        for message in reversed(MESSAGES):
            # Evolution may change the start of a number.
            if by_whatsapp and message["subject"] == "WhatsApp" and message["to"][-8:] == to.split("@")[0][-8:]:
                return re.search(r"\b\d{6}\b", message["text"])[0]
            if message["to"] == to and subject in message["subject"]:
                return re.search(r"\b\d{6}\b", message["text"])[0]
        time.sleep(0.5)
    sys.exit(f"no code arrived {'by WhatsApp' if by_whatsapp else 'by e-mail'}")


class Panel:
    """The variables of EasyPanel, with the secrets made as section 2 of deploy.md says."""

    def __init__(self):
        with open(f"{ROOT}/deploy/compose.prod.yml", encoding="utf-8") as file:
            required = set(re.findall(r"\$\{(\w+):\?\}", file.read()))
        self.fixed = {
            "WEB_URL": SITE, "S3_PUBLIC_ENDPOINT": FILES, "WHATSAPP_GATEWAY": "cloud_api", "EVOLUTION_INSTANCE": "otp-cloud",
            "EMAIL_FROM": "Imobflix <no-reply@mail.example.com>", "ALERT_EMAIL": "operation@example.com",
            "NEXT_PUBLIC_SUPPORT_EMAIL": "support@example.com", "SIGN_UP_OPEN": "true",
            "EVOLUTION_META_PHONE_NUMBER_ID": "100000000000001", "EVOLUTION_META_BUSINESS_ID": "200000000000002",
        }
        self.has_domains = False
        self.secrets = {name: secrets.token_hex(8 if name.endswith("ACCESS_KEY") else 32) for name in required - set(self.fixed)}
        self.save()

    def save(self, **more):
        with open(f"{WORK}/panel.env", "w", encoding="utf-8") as file:
            file.writelines(f"{name}={value}\n" for name, value in {**self.fixed, **self.secrets, **more}.items())


def compose_command(panel, *arguments):
    files = [f"{ROOT}/deploy/compose.prod.yml", f"{ROOT}/.github/scripts/start_from_zero.compose.yml"]
    if panel.has_domains:
        files.append(f"{ROOT}/.github/scripts/start_from_zero.domains.yml")
    command = ["docker", "compose", "--env-file", f"{WORK}/panel.env", *(part for file in files for part in ("-f", file))]
    return [*command, *arguments]


def compose(panel, *arguments):
    subprocess.run(compose_command(panel, *arguments), check=True)


DEPLOYED = ("up", "-d", "--no-build", "--wait", "--quiet-pull", "imobflix-caddy", "imobflix-evolution")


def deploy(panel):
    compose(panel, *DEPLOYED)


def content_of(volume):
    return shell("docker", "run", "--rm", "--network", "none", "-v", f"{volume}:/kept:ro", "postgres:18.7",
                 "find", "/kept", "-type", "f", "-exec", "sha256sum", "{}", "+")


def write_next_to_it():
    """The answer is what each volume has."""
    for volume in sorted(FORMER | OF_OTHERS):
        project, name = volume.split("_", 1)
        shell("docker", "volume", "create", "--label", f"com.docker.compose.project={project}",
              "--label", f"com.docker.compose.volume={name}", volume)
        shell("docker", "run", "--rm", "--network", "none", "-v", f"{volume}:/kept", "postgres:18.7",
              "sh", "-c", 'mkdir /kept/18 && echo "$1" > /kept/18/data', "sh", secrets.token_hex(16))
    return {volume: content_of(volume) for volume in FORMER | OF_OTHERS}


def turn_the_backup_of_the_test_on():
    os.makedirs("/opt/imobflix-backup")
    for path in (CRON, "/opt/imobflix-backup/backup.env"):
        with open(path, "w", encoding="utf-8") as file:
            file.write("# of the test\n")


def expect_the_instance(panel, says):
    """Nothing waits for this service, so `--wait` does not start it: in EasyPanel every service starts."""
    compose(panel, "up", "-d", "--no-build", "--no-deps", INSTANCE_SERVICE)
    shell("docker", "wait", container(INSTANCE_SERVICE))
    log = shell("docker", "logs", container(INSTANCE_SERVICE)).strip()
    expect(log.split("\n")[-1], says, f"the log of `{INSTANCE_SERVICE}` says how it ended")
    expect_that(not any(secret in log for secret in panel.secrets.values()), "and wrote no key")


def put_on_the_air(terminal, panel):
    """Section 3 of deploy.md, with the domains only after the WhatsApp instance."""
    deploy(panel)
    for service in ("imobflix-migrate", "imobflix-rustfs-key"):
        state = shell("docker", "inspect", "-f", "{{.State.Status}} {{.State.ExitCode}}", container(service)).strip()
        expect(state, "exited 0", f"`{service}` stopped with 0")
    expect_the_instance(panel, "WhatsApp instance ready: created now")
    expect_the_instance(panel, "WhatsApp instance ready: it was there")

    for address in (SITE, FILES):
        try:
            found = send(address)[0]
        except OSError:
            found = "nobody answers"
        expect(found, "nobody answers", f"until here nobody reaches {address}")
    expect(psql("SELECT count(*) FROM auth.users"), "0", "and nobody signed up")
    panel.has_domains = True
    deploy(panel)


def open_an_account(name, panel):
    """By /cadastro, with the codes that came by e-mail and by WhatsApp, and a customer with a file."""
    person = Person()
    person.sign_up(name)
    phone = person.phone[-8:]
    keys = {message["subject"] == "WhatsApp": message["key"] for message in MESSAGES
            if message["to"] == person.email or message["to"][-8:] == phone}
    expect(keys, {False: panel.secrets["RESEND_API_KEY"], True: panel.secrets["EVOLUTION_API_KEY"]},
           "both codes left with the keys that are in the panel now")
    person.ok("POST", "/workspaces", {"name": f"Conta de {name}", "document_type": "cpf", "document": new_cpf()})
    person.sign_in()
    customer, content = person.customer(f"Cliente de {name}"), pdf("rg")
    document = person.upload(f"/contact-documents?kind=identity&contact_id={customer}", "rg.pdf", content)
    url = person.ok("POST", f"/contact-documents/{document['id']}/reveals")["url"]
    expect_that(url.startswith(f"{FILES}/"), "the file opens at the public address")
    expect(rehearsal.digest(url), hashlib.sha256(content).hexdigest(), "and is the one that was sent")
    return person


def register(name):
    """Somebody who sends the form of /cadastro and confirms nothing."""
    stranger = Person()
    number = secrets.randbelow(9 * 10**7) + 10**7
    body = {"name": f"{name} Inventada", "email": f"{name.lower()}.{number}@example.com", "phone": f"119{number}",
            "password": f"Senha-longa-{number}!", "terms": True, "terms_version": stranger.ok("GET", "/terms")["version"]}
    status, answer = stranger.call("POST", "/sign-ups", body)
    return body["email"], status, answer


def misspell_the_sign_ups(panel):
    """The Deploy stops before it touches anything."""
    def running():
        return shell("docker", "ps", "-a", "--no-trunc", "--filter", "label=com.docker.compose.project=imobflix",
                     "--format", "{{.ID}} {{.Names}} {{.State}}")

    before = running()
    with open(f"{WORK}/panel.env", encoding="utf-8") as file:
        text = file.read()
    with open(f"{WORK}/panel.env", "w", encoding="utf-8") as file:
        file.write(text.replace("SIGN_UP_OPEN=true", "SIGNUP_OPEN=false"))
    refused = subprocess.run(compose_command(panel, *DEPLOYED), capture_output=True, text=True)
    expect_that(refused.returncode and "required variable SIGN_UP_OPEN is missing a value" in refused.stderr,
                "with the name misspelled the Deploy stops, with the words of the guide")
    expect((running(), send(f"{SITE}/api/health")[0]), (before, 200), "and the version that was on the air goes on, in the same containers")
    panel.save()


def expect_what_counts(terminal, sign_up, people):
    line = json.loads(terminal.run(DEPLOY, INSTANCE, "settings in force", api_container=container("imobflix-api")))
    fields = line["fields"]
    expect([fields[name] for name in ("sign_up", "terms", "properties", "broker_sites", "chat")], [sign_up, "none", "off", "off", "off"],
           "the log says what counts")
    names = ("database_role", "database_role_is_superuser", "database_role_rewrites_audit", "database_log")
    expect([fields[name] for name in names], ["imobflix_app", False, False, "terse"], "and what the API may do in the database")
    expect_that(int(fields["open_files"]) > 0 and fields["visitor_addresses"] >= 0, "with the limit of files and the count of addresses")
    expect((fields["people_ready"], fields["people_unfinished"]), people, "and how many people signed up, and how many did not finish")


def close_the_sign_ups(terminal, panel, owner, people):
    expect_what_counts(terminal, "open", (0, 0))
    panel.save(SIGN_UP_OPEN="false")
    deploy(panel)
    expect_what_counts(terminal, "closed", people)
    owner.sign_in()
    _, status, answer = register("Nina")
    expect((status, answer["error"]["code"]), (403, "sign_up_closed"), "nobody else signs up, and the owner still enters")


def who_signed_up(terminal):
    lines = [line.split("|") for line in terminal.run(NEXT, ZERO, WHO).strip().split("\n")]
    return [(email, has_finished) for email, _, has_finished in lines]


def volumes_left(terminal):
    lines = terminal.run(NEXT, ZERO, VOLUMES).strip().split("\n")[1:]
    return {line.split()[-1] for line in lines}


def destroy(terminal, panel):
    """Step 3. The answer is the panel of the new service."""
    left = "imobflix-left-behind"
    shell("docker", "create", "--name", left, "--label", "com.docker.compose.project=imobflix",
          "-v", "imobflix_rustfs-data-2:/data", "postgres:18.7")
    compose(panel, "down")
    found = [line.split()[0] for line in terminal.run(NEXT, ZERO, CONTAINERS).strip().split("\n")]
    expect(found, [left], "the list shows the container that was left, and no other")
    refused = terminal.run(NEXT, ZERO, "docker volume rm <name>", refused=True, name="imobflix_rustfs-data-2")
    expect_that("volume is in use" in refused, "its volume is not removed, with the words of the guide")
    for command in ("docker stop <name>", "docker rm <name>"):
        terminal.run(NEXT, ZERO, command, name=left)
    expect(terminal.run(NEXT, ZERO, CONTAINERS).strip(), "", "no container is left")

    expect(volumes_left(terminal), OURS | FORMER, "the list has the four volumes, the four former ones, and none of another project")
    for volume in sorted(OURS):
        terminal.run(NEXT, ZERO, "docker volume rm <name>", name=volume)
    expect(volumes_left(terminal), FORMER, "only the four former ones are left")

    new = Panel()
    expect(set(new.secrets.values()) & set(panel.secrets.values()), set(), "no secret is one of before")
    return new


def expect_production(terminal):
    """Section 4 of deploy.md: what does not need the domains."""
    environment = shell("docker", "inspect", "-f", "{{json .Config.Env}}", container("imobflix-api"))
    expect_that("APP_ENV=production" in json.loads(environment), "the API runs as production")
    pages = [send(f"{SITE}/entrar") for _ in range(2)]
    policies = [headers["Content-Security-Policy"] for _, headers, _ in pages]
    expect([status for status, _, _ in pages], [200, 200], "/entrar opens")
    expect_that("nonce-" in policies[0] and policies[0] != policies[1] and FILES in policies[0], "with a nonce that changes")
    expect_that("max-age" in pages[0][1]["Strict-Transport-Security"], "and only by https")
    answers = [send(f"{SITE}/api/health")[0], send(f"{SITE}/api/webhooks/evolution", "POST")[0],
               send(f"{FILES}/imobflix-private/")[0], send(f"{FILES}/rustfs/admin/v3/info")[0]]
    expect(answers, [200, 404, 403, 404], "the health, the webhook, the bucket and the administration answer as the guide says")
    answer = terminal.run(DEPLOY, CHECK, "AS rewrites_audit")
    expect_that(re.search(r"imobflix_app \| f\s+\| f", answer) and "terse" in answer, "the database has its protections")
    lines = terminal.run(DEPLOY, CHECK, "evolution-instances-2 postgres-data").strip().split("\n")
    services = [line.split(":")[1].strip().split("=")[-1] for line in lines]
    expect(services, ["imobflix-postgres", "imobflix-rustfs", "imobflix-evolution-postgres", "imobflix-evolution", "", "", "", ""],
           "each volume in use has its container, and the former ones have none")


def main():
    check_guides()
    if sys.argv[1:] == ["--check"]:
        print("every command of the guides was found")
        return
    rehearsal.prepare([])
    rehearsal.SITE, rehearsal.send, rehearsal.code_sent = SITE, send, code_sent
    start_the_outside()
    terminal, panel = Terminal(), Panel()
    compose(panel, "build", "imobflix-web")
    kept = write_next_to_it()

    print("\n=== The environment of the test", flush=True)
    put_on_the_air(terminal, panel)
    ana = open_an_account("Ana", panel)
    turn_the_backup_of_the_test_on()

    print("\n=== From zero, and somebody signs up before the owner closes the sign-ups", flush=True)
    terminal.run(NEXT, ZERO, BACKUP_OFF)
    expect([os.path.exists(path) for path in (CRON, "/opt/imobflix-backup", "/opt/imobflix-backup-of-the-test/backup.env")],
           [False, False, True], "the backup of the test runs no more, and its folder was kept")
    panel = destroy(terminal, panel)
    put_on_the_air(terminal, panel)
    early = open_an_account("Dora", panel)
    stranger, status, _ = register("Rui")
    expect(status, 201, "somebody else signs up in the meantime")
    close_the_sign_ups(terminal, panel, early, (1, 1))
    expect(who_signed_up(terminal), [(early.email, "t"), (stranger, "f")], "the guide shows who is not the owner")

    print("\n=== From zero again", flush=True)
    panel = destroy(terminal, panel)
    put_on_the_air(terminal, panel)
    owner = open_an_account("Dora", panel)
    misspell_the_sign_ups(panel)
    close_the_sign_ups(terminal, panel, owner, (1, 0))
    expect(who_signed_up(terminal), [(owner.email, "t")], "only the owner is in")
    expect_production(terminal)

    for before in (ana, early):
        status, _ = before.call("POST", "/sign-in", {"email": before.email, "password": before.password})
        expect(status, 401, "an account of before does not enter")
    expect(psql("SELECT count(*), min(name) FROM customers.contacts"), "1|Cliente de Dora", "no customer of before is in the database")
    expect(len(bucket()), 1, "no file of before is in the storage")
    expect({volume: content_of(volume) for volume in kept}, kept, "every volume next to it has the same bytes")
    print("\nThe site started from zero twice, by the guide, and nothing next to it was touched.")


if __name__ == "__main__":
    main()
