"""Restores a backup by the two guides, on a machine that is thrown away: restore_rehearsal.py <commit>, as root.

Every command of a restore comes out of the guides when this runs, so a wrong guide fails here. A command that the
guides gain or change in a way that this does not know fails too. `--check` only looks for them, without running any.
All the data is invented.

Limits: the version does not change on the way back, nobody left an agency, and the files of the photos of who was
erased are only looked at in the database after a plain restore, because the API erases them up to an hour later.
The developments, and the months of the rentals, enter when this version has them.
"""
import glob
import hashlib
import http.client
import json
import os
import random
import re
import secrets
import shutil
import struct
import subprocess
import sys
import textwrap
import time
import urllib.parse
import uuid
import zlib
from datetime import datetime, timedelta, timezone

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
PLAIN, AFTER, DEPLOY = "docs/ops/backup.md", "docs/ops/restore-after-changes.md", "docs/ops/deploy.md"
SITE = "http://localhost:3400"
FILES = "http://localhost:9000"
BACKUPS = "/opt/imobflix-backup"
WORK = "/opt/imobflix-rehearsal"
REAL_PATH = os.environ["PATH"]

ON = "Turn it on (once)"
RESTORE = "Restore"
REQUESTS = "Requests to erase and the chat"
ONE_FILE = "Files that left the bucket"
CLOSE, COPY = "1. Close the site", "4. Copy the current database"
BESIDE, KEEP, OPEN = "5. Restore next to the current one", "6. Keep what cannot go back", "7. Open again"
CHECK = "4. Check"

MIGRATIONS = f"{ROOT}/backend/crates/properties/migrations"
HAS_DEVELOPMENTS = bool(glob.glob(f"{MIGRATIONS}/*_developments.sql"))
HAS_MONTHS = bool(glob.glob(f"{MIGRATIONS}/*_rental_months.sql"))
PAYMENTS = "FROM properties.rental_month_records"

# Where a restore passes, each command must be run or be here.
NOT_NEEDED = {
    (PLAIN, RESTORE): ["RENAME TO imobflix_failed_", "ALTER DATABASE imobflix_before RENAME TO imobflix'"],
    (PLAIN, REQUESTS): [],
    (PLAIN, ONE_FILE): [],
    (AFTER, CLOSE): [],
    (AFTER, COPY): [],
    (AFTER, BESIDE): ["FROM pg_stat_activity"],
    (AFTER, KEEP): [
        "pg_terminate_backend",
        "psql -U imobflix -d postgres -l",
        "RENAME TO imobflix_failed_",
        "ALTER DATABASE imobflix_before RENAME TO imobflix'",
        "DELETE FROM properties.authorizations",
    ],
}
USED = {
    (PLAIN, ON): ["curl -fsSL -o backup.sh", "RESTIC_REPOSITORY=", "./backup.sh init"],
    (PLAIN, RESTORE): [
        "./backup.sh restore latest",
        "psql -U imobflix -d postgres -l",
        "ALTER DATABASE imobflix RENAME TO imobflix_before",
        "pg_restore",
        "> hide.sql",
        "for database in imobflix_before imobflix",
        "> departures.sql",
        "> terms-acceptances-",
        "UPDATE auth.sessions",
        "docker stop <rustfs container>",
        "SELECT id, name, document",
        "FROM properties.rentals r",
        *([PAYMENTS] if HAS_MONTHS else []),
        "DROP DATABASE imobflix_before",
    ],
    (PLAIN, REQUESTS): ["DO $$ BEGIN", "SELECT DISTINCT u.email", "SELECT w.name AS agency"],
    (PLAIN, ONE_FILE): ["-d imobflix_before -At > files-to-put-back.txt", "WITH listed (id)", "test -s files-to-put-back.txt"],
    (AFTER, CLOSE): ["docker stop"],
    (AFTER, COPY): ["pg_dump"],
    (AFTER, BESIDE): ["./backup.sh restore <id>", "pg_restore -l", "ALTER DATABASE imobflix RENAME TO imobflix_before"],
    (AFTER, KEEP): ["restore-keep.sql", "REVOKE CONNECT ON DATABASE imobflix_before", "> signed-authorization"],
    (DEPLOY, CHECK): ["AS rewrites_audit"],
}
# Written inside a sentence of the guide.
INLINE = {
    (PLAIN, RESTORE): ["docker stop <api container>"],
    (AFTER, OPEN): ["rm -r /opt/imobflix-backup/restored", "DROP DATABASE <name>"],
}


def sections(guide):
    """For each title, its text and its commands. The text has no commands, and a command loses the margin of its list."""
    found, title, block = {}, "", None
    with open(os.path.join(ROOT, guide), encoding="utf-8") as file:
        for line in file.read().split("\n"):
            if line.strip().startswith("```"):
                if block is not None:
                    found[title][1].append(textwrap.dedent("\n".join(block)))
                block = [] if block is None else None
            elif block is not None:
                block.append(line)
            else:
                if line.startswith("#"):
                    title = line.lstrip("#").strip()
                text, commands = found.get(title, ("", []))
                found[title] = (text + line + "\n", commands)
    return found


GUIDES = {guide: sections(guide) for guide in (PLAIN, AFTER, DEPLOY)}


def one(candidates, part, where):
    matching = [candidate for candidate in candidates if part in candidate]
    if len(matching) != 1:
        sys.exit(f"{where}: {len(matching)} commands with: {part}")
    return matching[0]


def command_of(guide, title, part):
    if title not in GUIDES[guide]:
        sys.exit(f"{guide}: no section {title}")
    text, commands = GUIDES[guide][title]
    if part in INLINE.get((guide, title), []):
        commands = sorted(set(re.findall(r"`([^`\n]+)`", text)))
    return one(commands, part, f"{guide}, {title}")


def check_guides():
    for (guide, title), parts in [*USED.items(), *INLINE.items(), *NOT_NEEDED.items()]:
        for part in parts:
            command_of(guide, title, part)
    for (guide, title), skipped in NOT_NEEDED.items():
        known = USED[guide, title] + skipped
        for command in GUIDES[guide][title][1]:
            if sum(part in command for part in known) != 1:
                sys.exit(f"{guide}, {title}: this rehearsal does not know the command:\n{command}")


def shell(*command, **options):
    return subprocess.run(command, check=True, capture_output=True, text=True, **options).stdout


def container(service):
    [found] = shell("docker", "ps", "-aq", "--filter", f"label=com.docker.compose.service={service}").split()
    return found


class Terminal:
    """Runs the commands of the guides one after the other, and stays in the folder where the last one ended."""

    folder = WORK

    def run(self, guide, title, part, **values):
        command = command_of(guide, title, part)
        names = {
            "postgres container": "imobflix-postgres", "postgres": "imobflix-postgres", "caddy": "imobflix-caddy",
            "api container": "imobflix-api", "api": "imobflix-api", "rustfs container": "imobflix-rustfs",
        }
        for name in set(re.findall(r"<([a-z][a-z0-9 ]*)>", command)):
            value = values.get(name.replace(" ", "_")) or (container(names[name]) if name in names else None)
            value = value or {"project": "imobflix", "date": f"{datetime.now():%Y-%m-%d}"}.get(name)
            if value is None:
                sys.exit(f"{guide}, {title}: no value for <{name}>")
            command = command.replace(f"<{name}>", value)
        print(f"\n--- {guide}, {title}\n{command[:400]}{' […]' if len(command) > 400 else ''}", flush=True)
        # `-e` alone does not stop at `one && other` when the first one fails.
        script = f"{command}\n[ $? -eq 0 ]\npwd > {WORK}/folder"
        path = REAL_PATH if "curl" in part else os.environ["PATH"]
        done = subprocess.run(["bash", "-ec", script], cwd=self.folder, text=True, stdout=subprocess.PIPE,
                              stderr=subprocess.STDOUT, env={**os.environ, "PATH": path})
        print(done.stdout[-6000:], flush=True)
        if done.returncode:
            sys.exit(f"{guide}, {title}: the command failed")
        with open(f"{WORK}/folder", encoding="utf-8") as file:
            self.folder = file.read().strip()
        return done.stdout


def expect(found, wanted, what):
    if found != wanted:
        sys.exit(f"NOT AS EXPECTED: {what}\n  expected {wanted!r}\n  found    {found!r}")
    print(f"ok: {what}", flush=True)


def expect_that(is_true, what):
    expect(bool(is_true), True, what)


def send(url, method="GET", body=None, headers=None):
    address = urllib.parse.urlsplit(url)
    connection = http.client.HTTPConnection("127.0.0.1", address.port, timeout=90)
    try:
        path = address.path + (f"?{address.query}" if address.query else "")
        connection.request(method, path, body, {"Host": address.netloc, **(headers or {})})
        response = connection.getresponse()
        return response.status, response.headers, response.read()
    finally:
        connection.close()


def digest(url):
    status, _, content = send(url)
    return hashlib.sha256(content).hexdigest() if status == 200 else status


class Person:
    """Somebody in a browser: their cookies, and the account of the page in what they change."""

    def __init__(self):
        self.cookies, self.workspace = {}, None

    def call(self, method, path, body=None, raw=None, headers=None):
        sent = {"Origin": SITE, "Cookie": "; ".join(f"{name}={value}" for name, value in self.cookies.items())}
        if method != "GET" and self.workspace:
            sent["X-Workspace-Id"] = self.workspace
        if body is not None:
            raw, sent["Content-Type"] = json.dumps(body).encode(), "application/json"
        status, answered, content = send(f"{SITE}/api{path}", method, raw, {**sent, **(headers or {})})
        for cookie in answered.get_all("Set-Cookie") or []:
            name, value = cookie.split(";")[0].split("=", 1)
            self.cookies.pop(name, None)
            if value:
                self.cookies[name] = value
        return status, json.loads(content) if content else None

    def ok(self, method, path, body=None, **options):
        status, answer = self.call(method, path, body, **options)
        if status >= 300:
            sys.exit(f"{method} {path}: {status} {answer}")
        return answer and answer.get("data")

    def upload(self, path, name, content):
        headers = {"X-File-Name": urllib.parse.quote(name), "Content-Type": "application/octet-stream"}
        return self.ok("POST", path, raw=content, headers=headers)

    def sign_in(self, email, password):
        self.cookies.clear()
        self.workspace = None
        self.ok("POST", "/sign-in", {"email": email, "password": password})
        self.workspace = self.ok("GET", "/me")["workspace"]["id"]


def code_sent(to, subject):
    query = urllib.parse.urlencode({"query": f'to:"{to}" subject:"{subject}"'})
    for _ in range(60):
        messages = json.loads(send(f"http://localhost:8025/api/v1/search?{query}")[2])["messages"]
        if messages:
            text = json.loads(send(f"http://localhost:8025/api/v1/message/{messages[0]['ID']}")[2])["Text"]
            return re.search(r"\b\d{6}\b", text)[0]
        time.sleep(0.5)
    sys.exit(f"no code arrived with the subject {subject}")


def new_cpf():
    digits = [1, *(random.randrange(10) for _ in range(7)), 2]
    for length in (9, 10):
        total = sum(digit * (length + 1 - place) for place, digit in enumerate(digits[:length]))
        digits.append(total * 10 % 11 % 10)
    return "".join(map(str, digits))


def picture(shade):
    """A PNG of 900 x 600, of another color for each shade."""
    row = b"\0" + b"".join(bytes((shade, column % 256, 90)) for column in range(900))

    def chunk(kind, content):
        return struct.pack(">I", len(content)) + kind + content + struct.pack(">I", zlib.crc32(kind + content))

    header = struct.pack(">IIBBBBB", 900, 600, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(row * 600)) + chunk(b"IEND", b"")


def pdf(name):
    return f"%PDF-1.7 {name}".encode() + random.randbytes(200_000)


def key():
    return str(uuid.uuid4())


def today():
    return (datetime.now(timezone.utc) - timedelta(hours=3)).date().isoformat()


def psql(sql, database="imobflix"):
    postgres = container("imobflix-postgres")
    return shell("docker", "exec", postgres, "psql", "-U", "imobflix", "-d", database, "-v", "ON_ERROR_STOP=1", "-Atc", sql).strip()


def bucket():
    """The files that are really in the storage."""
    listed = shell("docker", "run", "--rm", "--network", "none", "--volumes-from", f"{container('imobflix-rustfs')}:ro",
                   "postgres:18.7", "find", "/data/imobflix-private", "-name", "xl.meta")
    return {os.path.dirname(path) for path in listed.split()}


def expect_erased(files, what):
    for _ in range(30):
        left = files & bucket()
        if not left:
            break
        time.sleep(1)
    expect(left, set(), what)


def deploy():
    """What the button of EasyPanel does with the same commit."""
    files = [f"{ROOT}/deploy/compose.prod.yml", f"{ROOT}/.github/scripts/restore_rehearsal.compose.yml"]
    command = ["docker", "compose", "--env-file", f"{WORK}/panel.env"]
    for file in files:
        command += ["-f", file]
    subprocess.run([*command, "up", "-d", "--no-build", "--wait", "--quiet-pull", "imobflix-caddy", "mailpit"], check=True)


def prepare():
    os.makedirs(f"{WORK}/bin")
    with open(f"{ROOT}/deploy/compose.prod.yml", encoding="utf-8") as file:
        required = set(re.findall(r"\$\{(\w+):\?\}", file.read()))
    values = {name: secrets.token_hex(32 if name.startswith("AUTH_") else 16) for name in required}
    values |= {name: secrets.token_hex(8) for name in required if name.endswith("ACCESS_KEY")}
    values |= {name: "operation@example.com" for name in required if name.endswith("EMAIL") or name == "EMAIL_FROM"}
    values |= {"WEB_URL": SITE, "S3_PUBLIC_ENDPOINT": FILES, "PROPERTIES_ENABLED": "true", "DEVELOPMENTS_ENABLED": "true",
               "RENTAL_MONTHS_ENABLED": "true"}
    with open(f"{WORK}/panel.env", "w", encoding="utf-8") as file:
        file.writelines(f"{name}={value}\n" for name, value in values.items())
    # On Mondays backup.sh writes to the operation. Here nothing leaves.
    with open(f"{WORK}/bin/curl", "w", encoding="utf-8") as file:
        file.write("#!/bin/sh\ncat > /dev/null\n")
    os.chmod(f"{WORK}/bin/curl", 0o755)
    os.environ["PATH"] = f"{WORK}/bin:{REAL_PATH}"


def turn_the_backup_on(terminal, commit):
    terminal.run(PLAIN, ON, "curl -fsSL -o backup.sh", commit=commit)
    values = {
        "RESTIC_REPOSITORY": "/work/repository", "RESTIC_PASSWORD": secrets.token_hex(32),
        "AWS_ACCESS_KEY_ID": "invented", "AWS_SECRET_ACCESS_KEY": "invented", "KEEP_DAYS": "",
        "RESEND_API_KEY": "invented", "EMAIL_FROM": "operation@example.com", "ALERT_EMAIL": "operation@example.com",
    }
    lines = command_of(PLAIN, ON, "RESTIC_REPOSITORY=").split("\n")
    expect([line.split("=")[0] for line in lines], list(values), "backup.env has the lines that the guide shows")
    with open(f"{BACKUPS}/backup.env", "w", encoding="utf-8") as file:
        file.writelines(f"{name}={value}\n" for name, value in values.items())
    os.chmod(f"{BACKUPS}/backup.env", 0o600)
    answer = terminal.run(PLAIN, ON, "./backup.sh init")
    expect_that("backup finished" in answer, "the first copy ended with `backup finished`")


def newest_copy():
    copies = json.loads(shell(f"{BACKUPS}/backup.sh", "snapshots", "--json"))
    newest = max(copies, key=lambda copy: copy["time"])
    return newest["short_id"], newest["time"]


class Account:
    """The account of an invented broker, and what each restore must bring back or not."""

    def __init__(self):
        number = random.randrange(10**7, 10**8)
        self.mark = f"Marca{number}"
        self.email, self.password = f"ana.{number}@example.com", f"Senha-longa-{number}!"
        self.ana = ana = Person()
        phone = f"119{number}"
        ana.ok("POST", "/sign-ups", {"name": "Ana Inventada", "email": self.email, "phone": phone, "password": self.password,
                                     "terms": True, "terms_version": ana.ok("GET", "/terms")["version"]})
        ana.ok("POST", "/sign-ups/current/email/confirm", {"code": code_sent(self.email, "Código para confirmar seu")})
        ana.ok("POST", "/sign-ups/current/phone/confirm", {"code": code_sent(f"55{phone}@whatsapp.localhost", "WhatsApp para")})
        ana.ok("POST", "/workspaces", {"name": "Conta Inventada", "document_type": "cpf", "document": new_cpf()})
        self.sign_in()

    def sign_in(self):
        self.ana.sign_in(self.email, self.password)

    def customer(self, name):
        return self.ana.ok("POST", "/contacts", {"name": name, "whatsapp": f"629{random.randrange(10**7, 10**8)}"})["id"]

    def owned(self, owner, **data):
        """A property with its owner. The answer is its address."""
        body = {"action_id": key(), "purpose": "sale_and_rent", "category": "house", "state": "GO", "city": "Goiânia",
                "district": "Setor Bueno", **data}
        saved = self.ana.ok("POST", "/properties", body)
        self.ana.ok("PUT", f"/properties/{saved['id']}/owners", {"version": saved["version"], "contact_ids": [owner]})
        return f"/properties/{saved['id']}"

    def send_photo(self, album, shade):
        self.ana.upload(f"{album}?action_id={key()}&batch_id={key()}&place=1", "foto.png", picture(shade))
        for _ in range(120):
            photos = self.ana.ok("GET", album)
            if all(photo["status"] == "ready" for photo in photos):
                return
            if any(photo["status"] == "failed" for photo in photos):
                break
            time.sleep(1)
        sys.exit(f"a photo was not prepared: {photos}")

    def photos(self, album):
        """What opens at the address of every version of every photo."""
        return [[digest(version["url"]) for version in photo["versions"]] for photo in self.ana.ok("GET", album)]

    def opened(self, path):
        return digest(self.ana.ok("POST", f"{path}/reveals")["url"])

    def save_prices(self, starts_on, price_cents):
        body = {"action_id": key(), "catalog_version": self.ana.ok("GET", self.development)["catalog_version"],
                "starts_on": starts_on, "prices": [{"floor_plan_id": self.plan, "price_cents": price_cents}]}
        self.ana.ok("POST", f"{self.development}/price-lists", body)

    def expect_price(self, wanted, when):
        if HAS_DEVELOPMENTS:
            [plan] = self.ana.ok("GET", self.development)["floor_plans"]
            expect(plan["price"]["price_cents"], wanted, when)

    def rental_now(self):
        [rental] = self.ana.ok("GET", f"{self.house}/rentals")
        return rental

    def pay(self, month, kind, amount_cents, **data):
        address = f"{self.rental}/months/{month}"
        body = {"action_id": key(), "rental_version": self.rental_now()["version"],
                "month_version": self.ana.ok("GET", address)["version"],
                "record": {"kind": kind, "on": today(), "amount_cents": amount_cents, **data}}
        self.ana.ok("POST", f"{address}/records", body)

    def expect_months(self, wanted, when):
        """For January and February: what is missing from the tenant, and what is to be transferred to Olga."""
        if HAS_MONTHS:
            months = [self.ana.ok("GET", f"{self.rental}/months/{month}") for month in ("2026-01", "2026-02")]
            expect([(one["missing_cents"], one["to_transfer_cents"]) for one in months], wanted, f"{when}, the months are right")

    def launch(self):
        ana = self.ana
        body = {"action_id": key(), "name": "Residencial Inventado", "developer_name": "Construtora Exemplo",
                "category": "apartment", "state": "GO", "city": "Goiânia", "district": "Setor Bueno"}
        self.development = f"/developments/{ana.ok('POST', '/developments', body)['id']}"
        plan = {"name": "2 quartos", "category": "apartment", "private_area": "65.50", "bedrooms": 2, "availability": "available"}
        self.plan = ana.ok("POST", f"{self.development}/floor-plans", {"action_id": key(), "floor_plan": plan})["id"]
        self.save_prices("2026-01-01", 40_000_000)
        self.albums |= {"images of a development": f"{self.development}/photos",
                        "images of a floor plan": f"{self.development}/floor-plans/{self.plan}/photos"}
        self.send_photo(self.albums["images of a development"], 20)
        self.send_photo(self.albums["images of a floor plan"], 30)

    def authorize(self, address, owner, given_to, name, content):
        terms = {"purpose": "sale", "signer_ids": [owner], "given_to": given_to, "is_exclusive": False,
                 "starts_on": "2026-01-02", "has_no_end": True}
        edge = secrets.token_hex(16)
        form = (f'--{edge}\r\nContent-Disposition: form-data; name="terms"\r\n\r\n{json.dumps(terms)}\r\n--{edge}\r\n'
                f'Content-Disposition: form-data; name="file"; filename="{name}"\r\n'
                "Content-Type: application/pdf\r\n\r\n").encode() + content + f"\r\n--{edge}--\r\n".encode()
        return self.ana.ok("POST", f"{address}/authorizations?action_id={key()}", raw=form,
                           headers={"Content-Type": f"multipart/form-data; boundary={edge}"})["id"]

    def fill(self):
        ana, mark = self.ana, self.mark
        # Olga rents a house to Lia, and all of it stays.
        self.olga, self.lia = self.customer("Olga Inventada"), self.customer("Lia Inventada")
        self.house = self.owned(self.olga)
        self.contents = {"file of a customer": pdf("rg"), "file of a rental": pdf("contrato"),
                         "signed authorization": pdf("autorizacao")}
        document = ana.upload(f"/contact-documents?kind=identity&contact_id={self.lia}", "rg.pdf", self.contents["file of a customer"])
        terms = {"kind": "residential", "landlord_ids": [self.olga], "tenant_ids": [self.lia], "starts_on": "2026-01-01",
                 "has_no_end": True, "rent_cents": 250_000, "due_day": 5,
                 "management": {"rent_receiver": "broker", "fee_cents": 25_000, "fee_percentage": None, "fee_base": None,
                                "transfer_day": 5}}
        body = {"property_version": ana.ok("GET", self.house)["version"], "terms": terms}
        rental = ana.ok("POST", f"{self.house}/rentals?action_id={key()}", body)
        self.rental = f"{self.house}/rentals/{rental['id']}"
        contract = ana.upload(f"{self.rental}/files?kind=contract", "contrato.pdf", self.contents["file of a rental"])
        signed = self.contents["signed authorization"]
        self.document = document["id"]
        self.authorization = self.authorize(self.house, self.olga, "Conta Inventada", "autorizacao.pdf", signed)
        self.files = {"file of a customer": f"/contact-documents/{document['id']}",
                      "file of a rental": f"{self.rental}/files/{contract['id']}",
                      "signed authorization": f"{self.house}/authorizations/{self.authorization}/file"}
        self.send_photo(f"{self.house}/photos", 10)
        if HAS_MONTHS:
            control = {"rental_version": self.rental_now()["version"], "first_month": "2026-01", "charged_month": "current"}
            ana.ok("PUT", f"{self.rental}/month-control", control)
            self.pay("2026-01", "receipt", 250_000)
        self.expect_months([(0, 225_000), (250_000, 0)], "before the copy")

        self.albums = {"photos of a property": f"{self.house}/photos"}
        if HAS_DEVELOPMENTS:
            self.launch()
        self.images = {name: self.photos(album) for name, album in self.albums.items()}
        expect_that(all(len(photo) and all(isinstance(version, str) for version in photo)
                        for album in self.images.values() for photo in album), "every version of every photo opens")

        # Rui is erased after the copy, with a property that is only of Rui.
        before = bucket()
        self.rui = self.customer(f"Rui {mark}")
        self.gone = self.owned(self.rui, street=f"Rua {mark}", private_notes=f"Nota {mark}")
        ana.upload(f"/contact-documents?kind=identity&contact_id={self.rui}", f"rg-{mark}.pdf", pdf("rg"))
        ana.upload(f"{self.gone}/documents?kind=registry_record", f"matricula-{mark}.pdf", pdf("matricula"))
        self.authorize(self.gone, self.rui, f"Conta {mark}", f"autorizacao-{mark}.pdf", pdf("autorizacao"))
        self.files_of_rui = bucket() - before
        self.send_photo(f"{self.gone}/photos", 40)
        self.photos_of_rui = bucket() - before - self.files_of_rui
        expect((len(self.files_of_rui), len(self.photos_of_rui) > 1), (3, True), "the files and the photos of Rui are in the storage")
        expect_that(mark in self.dump(), "the database has the data of Rui")

    def anonymize(self, contact, name):
        preview = self.ana.ok("GET", f"/contacts/{contact}/anonymize")
        body = {
            "name": name,
            "erased_property_ids": [one["id"] for one in preview["properties"] if not one["has_other_owners"]],
            "erased_authorization_ids": [id for one in preview["erased_property_authorizations"] for id in one["ids"]],
            "erased_rental_file_ids": [one["id"] for one in preview["erased_rental_files"]],
        }
        return self.ana.call("POST", f"/contacts/{contact}/anonymize", body)

    def dump(self):
        return shell("docker", "exec", container("imobflix-postgres"), "pg_dump", "-U", "imobflix", "--data-only", "--inserts", "imobflix")

    def expect_no_trace_of_rui(self, when):
        # An event that nobody read yet still has what it says.
        for _ in range(30):
            left = [line for line in self.dump().split("\n") if self.mark in line]
            if not left:
                break
            time.sleep(1)
        expect(left, [], f"{when}, nothing of Rui is in the database")
        expect_erased(self.files_of_rui, f"{when}, no file of Rui is in the storage")

    def expect_files(self, when):
        for name, path in self.files.items():
            wanted = hashlib.sha256(self.contents[name]).hexdigest()
            expect(self.opened(path), wanted, f"{when}, the {name} opens, the same as it was sent")
        for name, album in self.albums.items():
            expect(self.photos(album), self.images[name], f"{when}, the {name} open, the same as before")

    def change(self):
        """What people did after the copy."""
        status, answer = self.anonymize(self.rui, f"Rui {self.mark}")
        expect(status, 204, f"Rui is anonymized {answer or ''}")
        self.expect_no_trace_of_rui("before any restore")
        expect_erased(self.photos_of_rui, "before any restore, no photo of Rui is in the storage")
        self.late = self.customer("Nina Inventada")
        if HAS_DEVELOPMENTS:
            self.save_prices(today(), 45_000_000)
        if HAS_MONTHS:
            self.pay("2026-01", "transfer", 225_000, contact_id=self.olga)
            self.pay("2026-02", "receipt", 100_000)
        self.ana.ok("POST", f"{self.rental}/ending", {"version": self.rental_now()["version"], "ended_on": today()})
        self.send_photo(self.albums["photos of a property"], 50)
        self.images_now = {**self.images, "photos of a property": self.photos(self.albums["photos of a property"])}
        expect(len(self.images_now["photos of a property"]), 2, "a second photo was sent after the copy")


def the_site_is_closed():
    try:
        send(f"{SITE}/api/health")
    except OSError:
        return True
    return False


def open_again(terminal, account):
    old = dict(account.ana.cookies)
    deploy()
    answer = terminal.run(DEPLOY, CHECK, "AS rewrites_audit")
    expect_that(re.search(r"imobflix_app \| f\s+\| f", answer), "the API has no power over the audit")
    left = Person()
    left.cookies = old
    expect(left.call("GET", "/me")[0], 401, "a session from before the restore does not open")
    account.sign_in()


def put_one_file_back(terminal, account):
    """Loses the file of a customer, and takes only it out of the copy, which also has the files of Rui."""
    terminal.folder = f"{BACKUPS}/restored"
    terminal.run(PLAIN, ONE_FILE, "WITH listed (id)", id=account.document)
    with open(f"{terminal.folder}/files-to-put-back.txt", encoding="utf-8") as file:
        [lost] = [f"/data/imobflix-private/{line}" for line in file.read().split()]
    before = bucket()
    expect_that(lost in before, "the guide lists the file of the customer, and only it")
    shell("docker", "run", "--rm", "--network", "none", "--volumes-from", container("imobflix-rustfs"), "postgres:18.7", "rm", "-r", lost)
    expect(before - bucket(), {lost}, "the file of the customer is lost")
    terminal.run(PLAIN, ONE_FILE, "test -s files-to-put-back.txt")
    expect(bucket(), before, "only the file of the customer is back")


def take_one_file_out(terminal, account):
    """The operation saves a signed authorization, to hand it over."""
    path = psql(f"SELECT workspace_id || '/' || storage_key FROM properties.authorizations WHERE id = '{account.authorization}'")
    answer = terminal.run(AFTER, KEEP, "> signed-authorization", id=account.authorization, path=path)
    wanted = account.contents["signed authorization"]
    with open(f"{terminal.folder}/signed-authorization", "rb") as file:
        expect_that(file.read() == wanted, "the signed authorization was saved, the same as it was sent")
    expect(answer.split("\n")[:2], [f"{path}|{len(wanted)}|autorizacao.pdf", f"{len(wanted)} signed-authorization"],
           "the guide shows the path, and the same size twice")


def go_back_after_changes(terminal, account, copy):
    print("\n=== Go back after people used the new version", flush=True)
    folder = terminal.folder = f"{WORK}/step-4"
    os.mkdir(folder)
    terminal.run(AFTER, CLOSE, "docker stop")
    expect_that(the_site_is_closed(), "the site is closed")
    shutil.copy(f"{ROOT}/docs/ops/restore-keep.sql", folder)
    terminal.run(AFTER, COPY, "pg_dump")
    terminal.run(AFTER, BESIDE, "./backup.sh restore <id>", id=copy, folder_of_step_4=folder)
    terminal.folder = folder
    expect_that("Archive created at" in terminal.run(AFTER, BESIDE, "pg_restore -l"), "the copy says its date")
    terminal.run(AFTER, BESIDE, "ALTER DATABASE imobflix RENAME TO imobflix_before")
    answer = terminal.run(AFTER, KEEP, "restore-keep.sql")
    expect(("ERROR" in answer, answer.strip().split("\n")[-1]), (False, "APPLIED"), "step 6 ended with `APPLIED` and no `ERROR`")
    expect_that(re.search(r"^\s*lost\s*\|", answer, re.M) and re.search(r"^\s*request\s*\|", answer, re.M), "step 6 showed the two lists")
    expect_that(re.search(r"^\s*lost\s*\|\s*id\s*\n[-+]+\n\(0 rows\)", answer, re.M), "nothing on the first list, as nothing of it was lost")
    terminal.run(AFTER, KEEP, "REVOKE CONNECT ON DATABASE imobflix_before")
    put_one_file_back(terminal, account)
    terminal.folder = folder
    open_again(terminal, account)
    take_one_file_out(terminal, account)

    when = "after going back"
    account.images = account.images_now
    account.expect_no_trace_of_rui(when)
    expect_erased(account.photos_of_rui, f"{when}, no photo of Rui is in the storage")
    expect(account.ana.ok("GET", f"/contacts/{account.rui}")["name"], "Pessoa removida", f"{when}, Rui stays anonymized")
    expect_that(account.ana.ok("GET", account.gone)["anonymized_at"], f"{when}, the property of Rui stays empty")
    account.expect_files(when)
    account.expect_price(45_000_000, f"{when}, the newest price is in force")
    expect(account.rental_now()["state"], "ended", f"{when}, the rental stays ended")
    account.expect_months([(0, 0), (150_000, 90_000)], when)
    status, answer = account.anonymize(account.olga, "Olga Inventada")
    expect((status, answer and answer["error"]["code"]), (409, "retention_period"), f"{when}, the ended rental still holds the owner")
    expect(account.ana.call("GET", f"/contacts/{account.late}")[0], 404, f"{when}, a customer from after the copy is lost, as the guide says")

    terminal.run(AFTER, OPEN, "rm -r /opt/imobflix-backup/restored")
    terminal.run(AFTER, OPEN, "DROP DATABASE <name>", name="imobflix_before")


def restore_the_copy(terminal, account, copy, copied_at):
    print("\n=== Restore, with the files lost too", flush=True)
    shell(f"{BACKUPS}/backup.sh")
    storage = container("imobflix-rustfs")
    shell("docker", "run", "--rm", "--network", "none", "--volumes-from", storage, "postgres:18.7", "find", "/data/imobflix-private", "-mindepth", "1", "-delete")
    expect(bucket(), set(), "the files are lost")

    # `latest` is now the current state: the guide says to use the ID.
    GUIDES[PLAIN][RESTORE] = (GUIDES[PLAIN][RESTORE][0], [
        command.replace("./backup.sh restore latest", f"./backup.sh restore {copy}") for command in GUIDES[PLAIN][RESTORE][1]
    ])
    terminal.run(PLAIN, RESTORE, f"./backup.sh restore {copy}")
    terminal.run(PLAIN, RESTORE, "docker stop <api container>")
    expect_that("imobflix_before" not in terminal.run(PLAIN, RESTORE, "psql -U imobflix -d postgres -l"), "no restore was started before")
    terminal.run(PLAIN, RESTORE, "ALTER DATABASE imobflix RENAME TO imobflix_before")
    terminal.run(PLAIN, RESTORE, "pg_restore")
    hidden = terminal.run(PLAIN, RESTORE, "> hide.sql").strip().split("\n")
    expect(hidden, [f"{account.ana.workspace}|{account.rui}", "CHECKED"], "step 4 hid only Rui, and ended with `CHECKED`")
    expect(terminal.run(PLAIN, RESTORE, "for database in imobflix_before imobflix").split(), ["t|t", "t|t"], "both versions have properties and photos")
    expect(terminal.run(PLAIN, RESTORE, "> departures.sql").split(), ["CHECKED"], "nobody left an agency")
    terminal.run(PLAIN, RESTORE, "> terms-acceptances-")
    [proof] = [name for name in os.listdir(terminal.folder) if name.startswith("terms-acceptances-")]
    with open(f"{terminal.folder}/{proof}", encoding="utf-8") as file:
        expect_that(account.email in file.read(), "the proof of who accepted the terms was saved")
    terminal.run(PLAIN, RESTORE, "UPDATE auth.sessions")
    expect(terminal.run(PLAIN, REQUESTS, "DO $$ BEGIN").split(), ["DO"], "the requests to erase and the chat answered `DO`")
    terminal.run(PLAIN, REQUESTS, "SELECT DISTINCT u.email")
    terminal.run(PLAIN, REQUESTS, "SELECT w.name AS agency")
    terminal.run(PLAIN, ONE_FILE, "-d imobflix_before -At > files-to-put-back.txt")
    expect(os.path.getsize(f"{terminal.folder}/files-to-put-back.txt"), 0, "no file left the bucket, as nobody left an agency")
    terminal.run(PLAIN, RESTORE, "docker stop <rustfs container>")
    open_again(terminal, account)

    when = "after the plain restore"
    ana = account.ana
    expect(ana.call("GET", f"/contacts/{account.rui}")[0], 404, f"{when}, Rui does not open")
    expect(ana.call("GET", account.gone)[0], 404, f"{when}, the property of Rui does not open")
    account.images["photos of a property"] = account.images["photos of a property"][:1]
    account.expect_files(when)
    account.expect_price(40_000_000, f"{when}, the price of the copy is in force, as the guide says")
    expect(account.rental_now()["state"], "in_force", f"{when}, the rental is in force again, as the guide says")
    account.expect_months([(0, 225_000), (250_000, 0)], when)
    if HAS_MONTHS:
        lost = terminal.run(PLAIN, RESTORE, PAYMENTS, copy=copied_at)
        found = re.findall(r"\| (2026-\d\d) +\| (receipt|transfer) +\|[^|]*\|[^|]*\| +(\d+) ", lost)
        wanted = [("2026-01", "transfer", "225000"), ("2026-02", "receipt", "100000")]
        expect(sorted(found), wanted, "the guide lists the payments of after the copy, and only them")
    expect(ana.call("GET", f"/contacts/{account.late}")[0], 404, f"{when}, a customer from after the copy is lost, as the guide says")
    removed = ana.ok("GET", "/contacts/removed")
    expect([one["id"] for one in removed], [account.rui], f"{when}, Rui is in Clientes removidos")
    expect_that(account.mark in terminal.run(PLAIN, RESTORE, "SELECT id, name, document", id=account.rui), "the guide shows who it is")
    expect_that(account.lia in terminal.run(PLAIN, RESTORE, "FROM properties.rentals r"), "the guide lists the rentals of before")
    status, answer = account.anonymize(account.rui, f"Rui {account.mark}")
    expect(status, 204, f"Rui is anonymized again {answer or ''}")
    account.expect_no_trace_of_rui("after step 8")
    photos = f"SELECT count(*) FROM properties.photos WHERE property_id = '{account.gone.split('/')[-1]}'"
    expect(psql(photos), "0", "after step 8, no photo of Rui is in the database")
    print(f"NOT PROVED: {len(account.photos_of_rui & bucket())} files of photos of Rui wait for the hourly routine of the API", flush=True)
    account.expect_files("after step 8")
    terminal.run(PLAIN, RESTORE, "DROP DATABASE imobflix_before")


def main():
    check_guides()
    if sys.argv[1:] == ["--check"]:
        print("every command of the guides was found")
        return
    [commit] = sys.argv[1:]
    prepare()
    terminal = Terminal()
    deploy()
    account = Account()
    account.fill()
    turn_the_backup_on(terminal, commit)
    copy, copied_at = newest_copy()
    account.change()
    go_back_after_changes(terminal, account, copy)
    restore_the_copy(terminal, account, copy, copied_at)
    print("\nBoth guides brought back what they say, and Rui did not come back.")


if __name__ == "__main__":
    main()
