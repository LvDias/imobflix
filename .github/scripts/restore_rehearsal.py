"""Restores a backup by the two guides, on a machine that is thrown away:
restore_rehearsal.py <commit> agency|packages|account|suspension, as root. Each one starts from nothing, so they run at the same time.

Every command of a restore comes out of the guides when this runs, so a wrong guide fails here. A command that the
guides gain or change in a way that this does not know fails too. `--check` only looks for them, without running any.
All the data is invented.

`agency`: first with nobody out of the agency, and then with a broker who left it after the copy. In both ways back a
broker who entered after the copy loses the membership, and gets a property back only when the same person is invited
again. The full way back also saves the files that the API erases when it opens, and opens that copy in a storage of its own.
It keeps the dashboards as they are now, one erased after the copy included, and the plain one brings back the ones of the copy.

Limits: the version does not change on the way back, and one without the tables of an agency is only imitated, by taking
them out of the restored database. The days to
contest a request to erase end because the database is told so, and so does the copy of who left wait to be confirmed
again. A plain restore never gets to that copy: it stops when somebody left. The files of the photos of who was erased
are only looked at in the database after a plain restore, because the API erases them up to an hour later.
The developments, and the months of the rentals, enter when this version has them.
The check of the CRECI is written straight in the database, because production does not open the review yet, so what the
profile and the area of our team say of it is NOT PROVED here, nor is the way out of "A CRECI is barred".

`packages`: another broker leaves, before the copy, and the properties are delivered: one whole, one without a file that
no copy has, and two whose only owner asked to be erased and got no answer, one in each way back. The 24 hours of a
decision and the days to answer end because the database is told so. The end of the 30 days of the agency is only the
mark that it leaves, because no production has that switch yet. No photo leaves with a broker here.

`account`: Ana, with an account of her own, asks to leave after the copy and is erased, and both ways back bring her data
back and erase it again. Caio takes part in her account, where his photo stays, and she in the one of Caio. The 30 days
are only the day written in the list, and the files have the age that the cleanup waits for. The Financeiro has no files.
In the complete restore the files prove nothing, because they had already left: the first `erase` and the plain restore do.
Each `erase` takes the dashboards of her account, and hers in the one of Caio, and leaves his.
Each account has a site with an address, a look and a template: `erase-site` takes hers, and the plain restore turns off his.
After the copy he changes the address, and an account that both ways back lose makes a site: nobody else gets any of them.
The first `erase` is interrupted while the database works, and what the guide says to do next finds out what was done.
NOT PROVED here: the first `close` with `asked_at=now`, 30 days that really pass, how long a large account takes and its
four indexes.

`suspension`: the account of Ana is suspended after the copy. It stays suspended in the complete restore, and after the
plain one the list suspends it again. The copy from before the column is only imitated, by taking the column and its
migration out of the restored database: step 6 stops, and the way out of the guide is followed until the site opens. Each
time, lifting the suspension gives the account back. The rows of the account of Caio are compared around every step, and
after each restore only what he opens.
NOT PROVED here: what EasyPanel does with a Deploy that waits for the API, a version that never had the column, and the page that explains the suspension.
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
import signal
import struct
import subprocess
import sys
import textwrap
import time
import urllib.parse
import uuid
import zlib
from datetime import datetime, timedelta, timezone
from types import SimpleNamespace

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
PLAIN, AFTER, DEPLOY = "docs/ops/backup.md", "docs/ops/restore-after-changes.md", "docs/ops/deploy.md"
ACCOUNT, SUSPENSION, CRECI = "docs/ops/erase-account.md", "docs/ops/suspend-account.md", "docs/ops/creci-check.md"
BLOCKED, HELD = "docs/ops/catalogue-block.md", "docs/ops/catalogue-hold.md"
SITE = "http://localhost:3400"
FILES = "http://localhost:9000"
BACKUPS = "/opt/imobflix-backup"
WORK = "/opt/imobflix-rehearsal"
REAL_PATH = os.environ["PATH"]

ON = "Turn it on (once)"
RESTORE = "Restore"
REQUESTS = "Requests to erase and the chat"
ADDRESSES = "The addresses of the sites"
ONE_FILE = "Files that left the bucket"
LOST = "Files that the storage lost"
GIVE_BACK = "Give the property back to its broker"
LOST_FILE = "A file of a property"
CLOSE, COPY = "1. Close the site", "4. Copy the current database"
BESIDE, KEEP, OPEN = "5. Restore next to the current one", "6. Keep what cannot go back", "7. Open again"
CHECK = "4. Check"
TEST = "Test a backup"
TEST_SERVICE = "Test a copy of the backup service"
WITH_SERVICE = "With a copy of the backup service"
AGENCIES = "Before turning on the properties of agencies"
WHO, FIND, SEE, APPLY, ERASE = "1. Confirm who is asking", "2. Find the person", "3. See what would change", "4. Close", "Erase"
INTERRUPTED = "If it was interrupted"
HAS_NO_PLACE = "An account is suspended"
FIND_IT, SEE_IT, SUSPEND = "1. Find the account", "2. See what would change", "3. Suspend"
BLOCK, HOLD = "3. Block", "3. Hold"
OFF_THE_AIR, AFTER_A_RESTORE = "The list of who is off the air", "After a restore"
TYPED = "read -r E_MAIL"
ID = r"[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}"

MIGRATIONS = f"{ROOT}/backend/crates/properties/migrations"
HAS_DEVELOPMENTS = bool(glob.glob(f"{MIGRATIONS}/*_developments.sql"))
HAS_UNITS = bool(glob.glob(f"{MIGRATIONS}/*_units.sql"))
HAS_MONTHS = bool(glob.glob(f"{MIGRATIONS}/*_rental_months.sql"))
PAYMENTS = "FROM properties.rental_month_records"

# Where a restore passes, each command must be run or be here.
NOT_NEEDED = {
    # What a person types goes into the next command by `typed`.
    (PLAIN, RESTORE): ["read -r COPY"],
    (BLOCKED, SEE_IT): ["read -r ACCOUNT"],
    (BLOCKED, BLOCK): [],
    (HELD, SEE_IT): ["read -r OFFER"],
    (HELD, HOLD): [],
    (PLAIN, REQUESTS): [],
    # For when the database in use was lost.
    (PLAIN, ADDRESSES): ["workspace_id AS account"],
    (PLAIN, ONE_FILE): [],
    (PLAIN, LOST): [],
    (PLAIN, WITH_SERVICE): [],
    (PLAIN, TEST_SERVICE): [],
    (AFTER, LOST_FILE): [],
    (AFTER, GIVE_BACK): [],
    (AFTER, CLOSE): [],
    (AFTER, COPY): [],
    (AFTER, BESIDE): ["FROM pg_stat_activity"],
    (AFTER, KEEP): [
        "pg_terminate_backend",
        "DELETE FROM properties.authorizations",
    ],
    (AFTER, OPEN): [],
    # For when the API does not enter by itself.
    (AFTER, HAS_NO_PLACE): ["docker logs --tail 50"],
    (CRECI, OFF_THE_AIR): [],
    # For who has not enough data in the copy.
    (CRECI, AFTER_A_RESTORE): ["PEOPLE='<id>,<id>'"],
    (SUSPENSION, FIND_IT): [],
    (SUSPENSION, SEE_IT): [],
    (SUSPENSION, SUSPEND): [],
    (ACCOUNT, WHO): [],
    (ACCOUNT, FIND): [],
    (ACCOUNT, SEE): [],
    (ACCOUNT, APPLY): [],
    (ACCOUNT, INTERRUPTED): [],
    (ACCOUNT, ERASE): [],
}
USED = {
    (PLAIN, ON): ["curl -fsSL -o backup.sh", "RESTIC_REPOSITORY=", "./backup.sh init"],
    (PLAIN, RESTORE): [
        "./backup.sh restore <id>",
        "psql -U imobflix -d postgres -l",
        "ALTER DATABASE imobflix RENAME TO imobflix_before",
        "RENAME TO imobflix_failed_",
        "ALTER DATABASE imobflix_before RENAME TO imobflix'",
        "pg_restore",
        "> hide.sql",
        "for database in imobflix_before imobflix",
        "> departures.sql",
        "> terms-acceptances-",
        "UPDATE auth.sessions",
        "UPDATE properties.photos",
        "< catalogue-after-restore.sql",
        "docker stop <rustfs container>",
        "SELECT id, name, document",
        "FROM properties.rentals r",
        *([PAYMENTS] if HAS_MONTHS else []),
        "DROP DATABASE imobflix_before",
    ],
    (PLAIN, REQUESTS): ["DO $$ BEGIN", "SELECT DISTINCT u.email", "SELECT w.name AS agency"],
    (PLAIN, ADDRESSES): ["> site-addresses.sql", "grep -qa reserve-site-addresses", "}}') reserve-site-addresses"],
    (PLAIN, ONE_FILE): ["-d imobflix_before -At > files-to-put-back.txt", "customers.contact_documents d WHERE d.id IN",
                        "test -s files-to-put-back.txt", "restore.py put files-to-put-back.txt", "FROM properties.departure_package_files f"],
    # restore_service_rehearsal.py runs these, and the scene `lost` of backup_service_rehearsal.py the ones of LOST.
    (PLAIN, WITH_SERVICE): ["docker stop <backup container>", "restore.py copies", "restore.py get <id>", "docker start -a <rustfs key container>",
                            "restore.py put", "roles.sh"],
    (PLAIN, LOST): ["mkdir -p /opt/imobflix-backup/lost", "get <newest id>", "get <id>", "docker rmi imobflix-restore"],
    (PLAIN, TEST_SERVICE): ["restore.py copies", "restore.py get latest", "tar xOf", "docker rm -fv restore-pg"],
    (AFTER, LOST_FILE): ["lost-property-files show", "AS outside", "lost-property-files accept", "lost-property-files undo"],
    (AFTER, GIVE_BACK): ["> brokers.sql"],
    (AFTER, CLOSE): ["docker stop"],
    (AFTER, COPY): ["pg_dump"],
    (AFTER, BESIDE): ["./backup.sh restore <id>", "cp /opt/imobflix-backup/restored/imobflix.dump", "pg_restore -l", "ALTER DATABASE imobflix RENAME TO imobflix_before"],
    (AFTER, KEEP): [
        "restore-keep.sql",
        "REVOKE CONNECT ON DATABASE imobflix_before",
        "psql -U imobflix -d postgres -l",
        "RENAME TO imobflix_failed_",
        "ALTER DATABASE imobflix_before RENAME TO imobflix'",
        "> signed-authorization",
        "grep -qa reserve-site-addresses",
        "}}') reserve-site-addresses",
    ],
    (AFTER, OPEN): ["> files-<date>.tar"],
    (PLAIN, TEST): ["--name restore-pg", "docker rm -fv restore-pg"],
    (DEPLOY, CHECK): ["AS rewrites_audit"],
    (DEPLOY, AGENCIES): ["(p.belongs_to IS NOT NULL)"],
    (AFTER, HAS_NO_PLACE): ["SELECT id, suspended_at", "SET suspended_at = NULL", "imobflix_app NOLOGIN", "imobflix_app LOGIN",
                            "SELECT rolcanlogin", "{{.State.Health.Status}}"],
    (CRECI, OFF_THE_AIR): ["c.barred_at AT TIME ZONE"],
    (CRECI, AFTER_A_RESTORE): ["echo APPLIED"],
    (SUSPENSION, FIND_IT): [TYPED, "FROM auth.users"],
    (SUSPENSION, SEE_IT): ["ROLLBACK;"],
    (SUSPENSION, SUSPEND): ["echo APPLIED"],
    (BLOCKED, SEE_IT): ["ROLLBACK;"],
    (BLOCKED, BLOCK): ["< catalogue-block.sql"],
    (HELD, SEE_IT): ["ROLLBACK;"],
    (HELD, HOLD): ["< catalogue-hold.sql"],
    (ACCOUNT, WHO): [TYPED, "LEFT JOIN auth.person_events"],
    (ACCOUNT, FIND): [TYPED, "FROM auth.users"],
    (ACCOUNT, SEE): ["ROLLBACK;"],
    (ACCOUNT, APPLY): ["echo APPLIED"],
    (ACCOUNT, INTERRUPTED): ["FROM pg_stat_activity", "FROM auth.account_closures"],
    (ACCOUNT, ERASE): ["-name xl.meta", "grep -qa erase-site", "}}') erase-site"],
}
# Written inside a sentence of the guide.
INLINE = {
    (PLAIN, RESTORE): ["docker stop <api container>", "rm -r /opt/imobflix-backup/restored"],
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


GUIDES = {guide: sections(guide) for guide in (PLAIN, AFTER, DEPLOY, ACCOUNT, SUSPENSION, CRECI, BLOCKED, HELD)}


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

    def written(self, guide, title, part, instead=None, **values):
        """The command with its values. `instead` is what the text of the guide says to write in place of something of it."""
        command = command_of(guide, title, part)
        for written, wanted in (instead or {}).items():
            expect(command.count(written), 1, f"the command has `{written}` once")
            command = command.replace(written, wanted)
        names = {
            "postgres container": "imobflix-postgres", "postgres": "imobflix-postgres", "caddy": "imobflix-caddy",
            "api container": "imobflix-api", "api": "imobflix-api", "rustfs container": "imobflix-rustfs",
            "backup container": "imobflix-backup", "rustfs key container": "imobflix-rustfs-key",
            "migrate container": "imobflix-migrate",
        }
        for name in set(re.findall(r"<([a-z][a-z0-9_ ]*)>", command)):
            value = values.get(name.replace(" ", "_")) or (container(names[name]) if name in names else None)
            value = value or {"project": "imobflix", "date": f"{datetime.now():%Y-%m-%d}"}.get(name)
            if value is None:
                sys.exit(f"{guide}, {title}: no value for <{name}>")
            command = command.replace(f"<{name}>", value)
        print(f"\n--- {guide}, {title}\n{command[:400]}{' […]' if len(command) > 400 else ''}", flush=True)
        return command

    def start(self, guide, title, part, **options):
        """In a group of its own, so that it can be interrupted whole, as by Ctrl-C."""
        return subprocess.Popen(["bash", "-c", self.written(guide, title, part, **options)], cwd=self.folder, start_new_session=True)

    def run(self, guide, title, part, refused=False, typed=None, **options):
        """`typed` is the e-mail that the person types into the block before this one, in the same terminal."""
        command = self.written(guide, title, part, **options)
        if typed is not None:
            command = f"{command_of(guide, title, TYPED)}\n{command}"
        # `-e` alone does not stop at `one && other` when the first one fails.
        script = f"{command}\n[ $? -eq 0 ]\npwd > {WORK}/folder"
        path = REAL_PATH if "curl" in part else os.environ["PATH"]
        done = subprocess.run(["bash", "-ec", script], cwd=self.folder, text=True, input=typed and f"{typed}\n", stdout=subprocess.PIPE,
                              stderr=subprocess.STDOUT, env={**os.environ, "PATH": path})
        print(done.stdout[-6000:], flush=True)
        if refused and done.returncode:
            return done.stdout
        if refused or done.returncode:
            sys.exit(f"{guide}, {title}: the command {'did not fail' if refused else 'failed'}")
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

    def sign_up(self, name, email=None, phone=None):
        number = random.randrange(10**7, 10**8)
        self.name, self.email = f"{name} Inventada", email or f"{name.lower()}.{number}@example.com"
        self.password = f"Senha-longa-{number}!"
        self.phone = phone = phone or f"119{number}"
        self.ok("POST", "/sign-ups", {"name": self.name, "email": self.email, "phone": phone, "password": self.password,
                                      "terms": True, "terms_version": self.ok("GET", "/terms")["version"]})
        self.ok("POST", "/sign-ups/current/email/confirm", {"code": code_sent(self.email, "Código para confirmar seu")})
        self.ok("POST", "/sign-ups/current/phone/confirm", {"code": code_sent(f"55{phone}@whatsapp.localhost", "WhatsApp para")})

    def sign_in(self):
        self.cookies.clear()
        self.workspace = None
        self.ok("POST", "/sign-in", {"email": self.email, "password": self.password})
        # Who left their only account has none.
        self.workspace = (self.ok("GET", "/me")["workspace"] or {}).get("id")

    def customer(self, name, **data):
        return self.ok("POST", "/contacts", {"name": name, "whatsapp": f"629{random.randrange(10**7, 10**8)}", **data})["id"]

    def property(self, owner=None, **data):
        """The answer is its address."""
        body = {"action_id": key(), "purpose": "sale_and_rent", "category": "house", "state": "GO", "city": "Goiânia",
                "district": "Setor Bueno", **data}
        saved = self.ok("POST", "/properties", body)
        if owner:
            self.ok("PUT", f"/properties/{saved['id']}/owners", {"version": saved["version"], "contact_ids": [owner]})
        return f"/properties/{saved['id']}"


def invite(owner, guest):
    """And the guest accepts."""
    owner.ok("POST", "/invitations", {"email": guest.email, "role": "broker"})
    link = mail_sent(guest.email, "Você recebeu um convite no Imobflix", r"#token=\S+")
    opened = guest.ok("POST", "/opened-invitation", {"token": link.removeprefix("#token=")})
    rule = opened.get("rule")
    accepted = {"invitation_id": opened["id"], "rule": rule and {"accepted": True, **rule}}
    guest.ok("POST", "/opened-invitation/accept", accepted)
    guest.sign_in()


def arrange(person, name):
    """A dashboard, with one card."""
    card = {"id": "lost", "kind": "numbers", "source": "lost_deals", "measures": ["count"], "period": "this_month", "title": name,
            "width": 3, "height": 3, "chart": "number"}
    person.ok("POST", "/dashboards", {"name": name, "cards": [card]})


def form(*fields):
    """Each field is its name, its content and, for a file, the name of the file."""
    edge = secrets.token_hex(16)
    body = b""
    for name, content, *file in fields:
        head = f'--{edge}\r\nContent-Disposition: form-data; name="{name}"'
        head += f'; filename="{file[0]}"\r\nContent-Type: application/pdf' if file else ""
        body += f"{head}\r\n\r\n".encode() + (content if file else content.encode()) + b"\r\n"
    return {"raw": body + f"--{edge}--\r\n".encode(), "headers": {"Content-Type": f"multipart/form-data; boundary={edge}"}}


def what_leaves(preview):
    """The ids that the page sends back, of everything that is erased with a customer."""
    return {
        "erased_property_ids": [one["id"] for one in preview["properties"] if not one["has_other_owners"]],
        "erased_authorization_ids": [id for one in preview["erased_property_authorizations"] for id in one["ids"]],
        "erased_rental_file_ids": [one["id"] for one in preview["erased_rental_files"]],
        "leaving_unit_ids": [one["id"] for one in preview.get("leaving_units", [])],
        "leaving_reservation_ids": [id for one in preview.get("leaving_units", []) for id in one["reservation_ids"]],
    }


def mail_sent(to, subject, pattern):
    query = urllib.parse.urlencode({"query": f'to:"{to}" subject:"{subject}"'})
    for _ in range(60):
        messages = json.loads(send(f"http://localhost:8025/api/v1/search?{query}")[2])["messages"]
        if messages:
            text = json.loads(send(f"http://localhost:8025/api/v1/message/{messages[0]['ID']}")[2])["Text"]
            return re.search(pattern, text)[0]
        time.sleep(0.5)
    sys.exit(f"no message arrived with the subject {subject}")


def code_sent(to, subject):
    return mail_sent(to, subject, r"\b\d{6}\b")


def new_cpf():
    digits = [1, *(random.randrange(10) for _ in range(7)), 2]
    for length in (9, 10):
        total = sum(digit * (length + 1 - place) for place, digit in enumerate(digits[:length]))
        digits.append(total * 10 % 11 % 10)
    return "".join(map(str, digits))


def new_cnpj():
    digits = [*(random.randrange(10) for _ in range(7)), 1, 0, 0, 0, 1]
    for length in (12, 13):
        total = sum(digit * ((length - 1 - place) % 8 + 2) for place, digit in enumerate(digits[:length]))
        digits.append(0 if total % 11 < 2 else 11 - total % 11)
    return "".join(map(str, digits))


def png(width, height, rows):
    """Each row starts with a zero, and has three bytes for each point."""
    def chunk(kind, content):
        return struct.pack(">I", len(content)) + kind + content + struct.pack(">I", zlib.crc32(kind + content))

    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")


def picture(shade):
    """A PNG of 900 x 600, of another color for each shade."""
    row = b"\0" + b"".join(bytes((shade, column % 256, 90)) for column in range(900))
    return png(900, 600, row * 600)


def pdf(name):
    return f"%PDF-1.7 {name}".encode() + random.randbytes(200_000)


def key():
    return str(uuid.uuid4())


def today():
    return (datetime.now(timezone.utc) - timedelta(hours=3)).date().isoformat()


def psql(sql, database="imobflix"):
    postgres = container("imobflix-postgres")
    return shell("docker", "exec", postgres, "psql", "-U", "imobflix", "-d", database, "-v", "ON_ERROR_STOP=1", "-Atc", sql).strip()


def expect_soon(sql, wanted, what):
    for _ in range(50):
        if psql(sql) == wanted:
            break
        time.sleep(0.1)
    expect(psql(sql), wanted, what)


class Holding:
    """Another session that holds a table, under a name of its own: the guide only counts `psql`."""

    def __init__(self, table):
        self.session = subprocess.Popen(
            ["docker", "exec", "-i", "-e", "PGAPPNAME=rehearsal", container("imobflix-postgres"), "psql", "-U", "imobflix",
             "-d", "imobflix", "-v", "ON_ERROR_STOP=1", "-q"], stdin=subprocess.PIPE, text=True)
        self.session.stdin.write(f"BEGIN;\nLOCK TABLE {table} IN SHARE MODE;\n")
        self.session.stdin.flush()
        expect_soon("SELECT count(*) FROM pg_locks l JOIN pg_stat_activity a USING (pid) WHERE a.application_name = 'rehearsal' "
                    f"AND l.relation = '{table}'::regclass AND l.granted", "1", f"another session holds {table}")

    def release(self):
        self.session.communicate("ROLLBACK;\n")
        expect(self.session.returncode, 0, "the other session let it go")


def bucket():
    """The files that are really in the storage."""
    listed = shell("docker", "run", "--rm", "--network", "none", "--volumes-from", f"{container('imobflix-rustfs')}:ro",
                   "postgres:18.7", "find", "/data/imobflix-private", "-name", "xl.meta")
    return {os.path.dirname(path) for path in listed.split()}


def in_storage(name, *command):
    """Runs `rc` in the container of a storage, as the guide does. `r` is that storage."""
    script = """encode() { jq -rn --arg value "$1" '$value | @uri'; }
        export RC_CONFIG_DIR=/tmp RC_HOST_r="http://$(encode "$RUSTFS_ACCESS_KEY"):$(encode "$RUSTFS_SECRET_KEY")@localhost:9000"
        rc "$@"
    """
    return subprocess.run(["docker", "exec", name, "sh", "-c", script, "sh", *command], check=True, stdout=subprocess.PIPE).stdout


def id_of_a_day_ago():
    moment = int((time.time() - 25 * 3600) * 1000)
    return uuid.UUID(int=moment << 80 | 7 << 76 | random.getrandbits(12) << 64 | 2 << 62 | random.getrandbits(62))


def sent_a_day_ago(table, id):
    """The cleanup reads the age of a file in its name, so the file gets an older one. The answer is where it is."""
    workspace, key_now = psql(f"SELECT workspace_id, storage_key FROM {table} WHERE id = '{id}'").split("|")
    folder, name = key_now.rsplit("/", 1)
    key_then = f"{folder}/{id_of_a_day_ago()}.{name.split('.')[1]}"
    at = f"r/imobflix-private/{workspace}"
    in_storage(container("imobflix-rustfs"), "object", "copy", f"{at}/{key_now}", f"{at}/{key_then}")
    psql(f"UPDATE {table} SET storage_key = '{key_then}' WHERE id = '{id}'")
    return f"{workspace}/{key_then}"


def expect_erased(files, what):
    for _ in range(30):
        left = files & bucket()
        if not left:
            break
        time.sleep(1)
    expect(left, set(), what)


def compose_command(*arguments, folder=ROOT):
    files = [f"{folder}/deploy/compose.prod.yml", f"{ROOT}/.github/scripts/restore_rehearsal.compose.yml"]
    command = ["docker", "compose", "--env-file", f"{WORK}/panel.env"]
    for file in files:
        command += ["-f", file]
    return [*command, *arguments]


def compose(*arguments, folder=ROOT):
    subprocess.run(compose_command(*arguments, folder=folder), check=True)


DEPLOYED = ("up", "-d", "--no-build", "--wait", "--quiet-pull", "imobflix-caddy", "mailpit")


def deploy(folder=ROOT):
    """What the button of EasyPanel does with the same commit."""
    compose(*DEPLOYED, folder=folder)


def turn(switch, value):
    """In the panel: it counts from the next Deploy."""
    with open(f"{WORK}/panel.env", encoding="utf-8") as file:
        lines = [line for line in file if not line.startswith(f"{switch}=")]
    with open(f"{WORK}/panel.env", "w", encoding="utf-8") as file:
        file.writelines([*lines, f"{switch}={value}\n"])


def expect_from_the_routines(sql, wanted, what):
    """They run when the API starts, and then once an hour. A property may need three times."""
    for _ in range(5):
        shell("docker", "restart", container("imobflix-api"))
        deploy()
        for _ in range(20):
            if psql(sql) == wanted:
                return expect(wanted, wanted, what)
            time.sleep(1)
    expect(psql(sql), wanted, what)


def prepare(switches):
    # The runner gives /opt a default ACL, and with one the `umask` of the guide does nothing. A server has none.
    acl = "system.posix_acl_default"
    if acl in os.listxattr("/opt"):
        print("/opt has a default ACL: removed", flush=True)
        os.removexattr("/opt", acl)
    os.makedirs(f"{WORK}/bin")
    with open(f"{ROOT}/deploy/compose.prod.yml", encoding="utf-8") as file:
        required = set(re.findall(r"\$\{(\w+):\?\}", file.read()))
    values = {name: secrets.token_hex(32 if name.startswith("AUTH_") else 16) for name in required}
    values |= {name: secrets.token_hex(8) for name in required if name.endswith("ACCESS_KEY")}
    values |= {name: "operation@example.com" for name in required if name.endswith("EMAIL") or name == "EMAIL_FROM"}
    values |= {"WEB_URL": SITE, "S3_PUBLIC_ENDPOINT": FILES, "SIGN_UP_OPEN": "true", **{name: "true" for name in switches}}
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


# What depends on who makes the copies. restore_service_rehearsal.py has its own of these and of turn_the_backup_on.

def make_a_copy(is_whole=True):
    """Only the service checks whether a file is missing."""
    shell(f"{BACKUPS}/backup.sh")


def get_the_copy(terminal, copy):
    terminal.run(PLAIN, RESTORE, f"./backup.sh restore {copy}")


def get_beside(terminal, copy, folder):
    terminal.run(AFTER, BESIDE, "./backup.sh restore <id>", id=copy, folder_of_step_4=folder)


def put_every_file_back(terminal):
    terminal.run(PLAIN, RESTORE, "docker stop <rustfs container>")


def put_the_listed_back(terminal):
    terminal.run(PLAIN, ONE_FILE, "test -s files-to-put-back.txt")


def newest_copy():
    copies = json.loads(shell(f"{BACKUPS}/backup.sh", "snapshots", "--json"))
    newest = max(copies, key=lambda copy: copy["time"])
    return newest["short_id"], newest["time"]


class Account:
    """The account of an invented broker, and what each restore must bring back or not."""

    def __init__(self):
        self.mark = f"Marca{random.randrange(10**7, 10**8)}"
        self.ana = Person()
        self.ana.sign_up("Ana")
        self.ana.ok("POST", "/workspaces", {"name": "Conta Inventada", "document_type": "cpf", "document": new_cpf()})
        self.ana.sign_in()

    def send_photo(self, album, shade):
        self.ana.upload(f"{album}?action_id={key()}&batch_id={key()}&place=1", "foto.png", picture(shade))
        # publish_rehearsal.py calls this with only `ana`.
        Account.wait_for_photos(self, album)

    def wait_for_photos(self, album):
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

    def reserve(self, contact):
        """A deal of the customer, with a unit that it reserves."""
        ana, terms = self.ana, {"floor_plan_id": self.plan, "block": None, "number": "101", "floor": None, "price_cents": None}
        unit = ana.ok("POST", f"{self.development}/units", {"action_id": key(), "unit": terms})["id"]
        self.unit = f"{self.development}/units/{unit}"
        body = {"contact_id": contact, "intent": "buy", "development_id": self.development.split("/")[-1], "floor_plan_id": self.plan}
        deal = ana.ok("POST", "/deals", body)["id"]
        version = ana.ok("GET", f"/deals/{deal}")["version"]
        ana.ok("PATCH", f"/deals/{deal}", {"version": version, "unit_id": unit})
        body = {"action_id": key(), "version": ana.ok("GET", self.unit)["version"], "deal_id": deal,
                "ends_at": "2999-01-01T12:00:00-03:00", "accepts_missing_registration": True}
        ana.ok("POST", f"{self.unit}/reservation", body)
        self.expect_reservation("reserved", deal, "before the copy")

    def expect_reservation(self, situation, deal, when):
        if HAS_UNITS:
            unit = self.ana.ok("GET", self.unit)
            expect((unit["situation"], unit["reservation"]["deal_id"]), (situation, deal), f"{when}, the reservation is right")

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

    def expect_fees(self, wanted, when):
        """The fees of the rental that wait for a review: the month and the amount. An event brings each one."""
        if HAS_MONTHS:
            def waiting():
                return sorted((one["month"], one["amount"]) for one in self.ana.ok("GET", "/finance/rental-fees?view=to_review"))
            expect_later(waiting, wanted, f"{when}, the fees to review are the expected ones")

    def expect_template(self, name, when):
        [template] = self.ana.ok("GET", "/contract-templates")
        expect(template["name"], name, f"{when}, the template of contract is the expected one")

    def check_the_creci(self):
        """Straight in the database, because production does not open the review yet."""
        self.ana_id = self.ana.ok("GET", "/me")["id"]
        saved = psql(
            "INSERT INTO auth.broker_profiles (user_id, full_name, professional_name, document_type, document, identification_version, "
            "creci_number, creci_state, creci_type, creci_status, creci_version, created_at, updated_at) "
            f"VALUES ('{self.ana_id}', 'Ana Inventada', 'Ana Inventada', 'cpf', '{new_cpf()}', 1, '12345', 'GO', 'individual', 'active', 1, now(), now()); "
            "INSERT INTO auth.creci_checks (user_id, full_name, professional_name, document_type, document, creci_number, creci_state, "
            "creci_type, decision, source, decided_at, decided_by_user_id, check_again_on, version, created_at, updated_at) "
            "SELECT user_id, full_name, professional_name, document_type, document, creci_number, creci_state, creci_type, 'approved', "
            f"'council_search', now(), '{key()}', current_date + 180, 1, now(), now() FROM auth.broker_profiles WHERE user_id = '{self.ana_id}'")
        expect(saved.split("\n"), ["INSERT 0 1", "INSERT 0 1"], "the CRECI of Ana is approved")

    def expect_creci(self, decision, when):
        found = psql(f"SELECT decision, barred_at IS NOT NULL FROM auth.creci_checks WHERE user_id = '{self.ana_id}'")
        expect(found, f"{decision}|{'f' if decision == 'approved' else 't'}", f"{when}, the CRECI of Ana is {decision}")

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
        self.contents["file of a development"] = pdf("book")
        book = ana.upload(f"{self.development}/files?kind=book", "book.pdf", self.contents["file of a development"])
        self.files["file of a development"] = f"{self.development}/files/{book['id']}"

    def authorize(self, address, owner, given_to, name, content):
        terms = {"purpose": "sale", "signer_ids": [owner], "given_to": given_to, "is_exclusive": False,
                 "starts_on": "2026-01-02", "has_no_end": True}
        sent = form(("terms", json.dumps(terms)), ("file", content, name))
        return self.ana.ok("POST", f"{address}/authorizations?action_id={key()}", **sent)["id"]

    def fill(self):
        ana, mark = self.ana, self.mark
        # Olga rents a house to Lia, and all of it stays.
        self.olga, self.lia = ana.customer("Olga Inventada"), ana.customer("Lia Inventada")
        self.house = ana.property(self.olga)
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
        self.expect_fees([("2026-01", 25_000)], "before the copy")
        body = {"action_id": key(), "kind": "contract", "name": "Contrato da cópia", "text": "Contrato inventado."}
        self.template = f"/contract-templates/{ana.ok('POST', '/contract-templates', body)['id']}"
        self.check_the_creci()

        self.albums = {"photos of a property": f"{self.house}/photos"}
        if HAS_DEVELOPMENTS:
            self.launch()
        self.images = {name: self.photos(album) for name, album in self.albums.items()}
        expect_that(all(len(photo) and all(isinstance(version, str) for version in photo)
                        for album in self.images.values() for photo in album), "every version of every photo opens")

        # Rui is erased after the copy, with a property that is only of Rui.
        before = bucket()
        self.rui = ana.customer(f"Rui {mark}")
        self.gone = ana.property(self.rui, street=f"Rua {mark}", private_notes=f"Nota {mark}")
        ana.upload(f"/contact-documents?kind=identity&contact_id={self.rui}", f"rg-{mark}.pdf", pdf("rg"))
        ana.upload(f"{self.gone}/documents?kind=registry_record", f"matricula-{mark}.pdf", pdf("matricula"))
        self.authorize(self.gone, self.rui, f"Conta {mark}", f"autorizacao-{mark}.pdf", pdf("autorizacao"))
        if HAS_UNITS:
            self.reserve(self.rui)
        self.files_of_rui = bucket() - before
        self.send_photo(f"{self.gone}/photos", 40)
        self.photos_of_rui = bucket() - before - self.files_of_rui
        expect((len(self.files_of_rui), len(self.photos_of_rui) > 1), (3, True), "the files and the photos of Rui are in the storage")
        expect_that(mark in self.dump(), "the database has the data of Rui")

    def anonymize(self, contact, name):
        preview = self.ana.ok("GET", f"/contacts/{contact}/anonymize")
        return self.ana.call("POST", f"/contacts/{contact}/anonymize", {"name": name, **what_leaves(preview)})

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
        self.expect_reservation("deal_ended", None, "before any restore")
        expect_erased(self.photos_of_rui, "before any restore, no photo of Rui is in the storage")
        self.late = self.ana.customer("Nina Inventada")
        if HAS_DEVELOPMENTS:
            self.save_prices(today(), 45_000_000)
            self.erased_file = self.files.pop("file of a development")
            self.ana.ok("DELETE", self.erased_file)
        self.ana.ok("PUT", self.template, {"version": self.ana.ok("GET", self.template)["version"], "kind": "contract",
                                           "name": "Contrato de agora", "text": "Contrato inventado."})
        psql("UPDATE auth.creci_checks SET decision = 'suspended', reason = 'reported', source = NULL, check_again_on = NULL, "
             f"barred_at = now(), version = 2 WHERE user_id = '{self.ana_id}'")
        self.expect_creci("suspended", "before any restore")
        if HAS_MONTHS:
            [fee] = self.ana.ok("GET", "/finance/rental-fees?view=to_review")
            self.ana.ok("PUT", f"/finance/rental-fees/{fee['id']}/review", {"answer": "discarded"})
            self.pay("2026-01", "transfer", 225_000, contact_id=self.olga)
            self.pay("2026-02", "receipt", 100_000)
        self.expect_fees([("2026-02", 10_000)], "before any restore")
        self.ana.ok("POST", f"{self.rental}/ending", {"version": self.rental_now()["version"], "ended_on": today()})
        self.send_photo(self.albums["photos of a property"], 50)
        self.images_now = {**self.images, "photos of a property": self.photos(self.albums["photos of a property"])}
        expect(len(self.images_now["photos of a property"]), 2, "a second photo was sent after the copy")
        # Nothing in the copy points to these two.
        income, record = pdf("renda"), pdf("matricula")
        document = self.ana.upload(f"/contact-documents?kind=proof_of_income&contact_id={self.lia}", "renda.pdf", income)["id"]
        house = self.ana.property(self.olga)
        paper = self.ana.upload(f"{house}/documents?kind=registry_record", "matricula.pdf", record)["id"]
        self.sent_late = {sent_a_day_ago("customers.contact_documents", document): income,
                          sent_a_day_ago("properties.documents", paper): record}
        opened = [self.opened(f"/contact-documents/{document}"), self.opened(f"{house}/documents/{paper}")]
        expect(opened, [hashlib.sha256(content).hexdigest() for content in (income, record)], "two files sent after the copy open")


class Agency:
    """Dora has an agency with two brokers, Bia and Caio. Each property is named by what happens to it after the copy."""

    def __init__(self):
        self.dora, self.bia, self.caio, self.eva, self.nara = (Person() for _ in range(5))
        self.dora.sign_up("Dora")
        self.dora.ok("POST", "/workspaces", {"kind": "agency", "name": "Imobiliária Inventada", "document_type": "cnpj",
                                             "document": new_cnpj()})
        self.dora.sign_in()
        for broker, name in ((self.bia, "Bia"), (self.caio, "Caio")):
            broker.sign_up(name)
            self.enter(broker)
        # She has no account yet, and is another person for who was lost.
        self.eva.sign_up("Eva")

        bia, caio = self.bia, self.caio
        mine = {"ownership": "me"}
        self.handed_over = bia.property(bia.customer("Rosa Inventada", **mine), belongs_to="agency", street="Rua Inventada")
        self.without_captor = bia.property(belongs_to="agency")
        self.saulo = bia.customer("Saulo Inventado", **mine)
        self.taken = bia.property(self.saulo, belongs_to="captor")
        held = bia.customer("Tito Inventado", **mine)
        self.waiting = bia.property(held, belongs_to="captor")
        # A proposal keeps the deal and its customer in the agency when the broker leaves, and so the property of that customer.
        deal = bia.ok("POST", "/deals", {"contact_id": held, "intent": "buy", "property_title": "Casa Inventada"})["id"]
        bia.ok("POST", "/activities", {"deal_id": deal, "kind": "proposal", "text": "Proposta inventada",
                                       "occurred_at": datetime.now(timezone.utc).isoformat()})
        self.asked = caio.property(caio.customer("Vera Inventada", **mine), belongs_to="captor")
        self.request = self.ask(caio, self.asked)
        self.for_nara = bia.property(belongs_to="agency")
        # Zilda asks to be erased, and only one of the two properties leaves with her: the other one is also of Yara.
        self.zilda = caio.customer("Zilda Inventada", **mine)
        caio.property(self.zilda, belongs_to="captor")
        self.shared = caio.property(belongs_to="captor")
        self.set_owners(self.shared, [self.zilda, caio.customer("Yara Inventada", **mine)])
        self.ask_to_erase_zilda()

    def enter(self, broker):
        invite(self.dora, broker)
        self.ids = {member["name"]: member["id"] for member in self.dora.ok("GET", "/members?per_page=100")}

    def set_owners(self, address, owners):
        version = self.caio.ok("GET", address)["version"]
        self.caio.ok("PUT", f"{address}/owners", {"version": version, "contact_ids": owners})

    def leaves_with_zilda(self):
        return what_leaves(self.dora.ok("GET", f"/contacts/{self.zilda}/erasure-items"))

    def ask_to_erase_zilda(self):
        leaves = self.leaves_with_zilda()
        expect([len(ids) for ids in leaves.values()], [1, 0, 0, 0, 0], "one property leaves with Zilda")
        ids = [(name, id) for name, ids in leaves.items() for id in ids]
        sent = form(("reason", "A pessoa pediu"), ("current_password", self.dora.password), *ids)
        self.erasure = self.dora.ok("POST", f"/contacts/{self.zilda}/erasure-requests", **sent)["id"]
        expect(self.confirmed(), 1, "what leaves with Zilda is confirmed")

    def confirmed(self):
        return int(psql("SELECT count(*) FROM customers.confirmed_erasures"))

    def zilda_waits(self):
        """Since when, as Dora reads it."""
        [request] = [one for one in self.dora.ok("GET", f"/erasure-requests?contact_id={self.zilda}") if one["id"] == self.erasure]
        expect(request["status"], "open", "the request about Zilda is open")
        return request["items_waiting_since"]

    def let_the_erasure_of_zilda_wait(self):
        """More leaves than was confirmed, and the days to contest are over: the routine of the API asks Dora again."""
        self.set_owners(self.shared, [self.zilda])
        psql(f"UPDATE customers.erasure_requests SET contest_until = contest_until - 30 WHERE id = '{self.erasure}'")
        shell("docker", "restart", container("imobflix-api"))
        deploy()
        for _ in range(60):
            if self.zilda_waits():
                break
            time.sleep(1)
        self.waits_since = self.zilda_waits()
        expect_that(self.waits_since, "the erasure of Zilda waits to be confirmed again")

    def expect_zilda_is_there(self, when):
        expect(self.caio.ok("GET", f"/contacts/{self.zilda}")["name"], "Zilda Inventada", f"{when}, Zilda was not erased")

    def confirm_zilda_again(self, when):
        body = {"current_password": self.dora.password, **self.leaves_with_zilda()}
        self.dora.ok("POST", f"/contacts/{self.zilda}/erasure-items", body)
        expect_that(self.confirmed(), f"{when}, Dora confirms again what leaves with Zilda")

    def sign_in(self):
        for person in (self.dora, self.bia, self.caio):
            person.sign_in()

    def ask(self, captor, address, side="agency"):
        return captor.ok("POST", f"{address}/side-requests", {"belongs_to": side})["id"]

    def give(self, address, broker):
        body = {"version": self.dora.ok("GET", address)["version"], "member_id": self.ids[broker.name]}
        self.dora.ok("PUT", f"{address}/captor", body)

    def state(self):
        """Whose each property is, who looks after it, whether it left, and every request to change its side."""
        rows = psql("SELECT id, belongs_to, captor_member_id, leaving_since, transferred_at FROM properties.properties "
                    "WHERE belongs_to IS NOT NULL ORDER BY id; SELECT s::text FROM properties.side_requests s ORDER BY id; "
                    "SELECT d::text FROM properties.departure_properties d ORDER BY property_id")
        return rows.split("\n")

    def expect_state(self, terminal, wanted, what):
        expect(self.state(), wanted, what)
        expect(terminal.run(DEPLOY, AGENCIES, "(p.belongs_to IS NOT NULL)").strip(), "0", "every property is on the right kind of account")

    def expect_opens(self, address, wanted, what):
        """Who opens all of the property, among Dora, Bia and Caio."""
        found = [person.call("GET", address)[0] == 200 for person in (self.dora, self.bia, self.caio)]
        expect(found, wanted, what)

    def expect_request(self, wanted, when):
        [request] = self.dora.ok("GET", f"/properties/side-requests?property_id={self.asked.split('/')[-1]}")
        expect((request["id"], request["status"]), (self.request, wanted), f"{when}, the request to change side is {wanted}")

    def change(self):
        """What the agency did after the copy, with nobody out of it."""
        self.give(self.handed_over, self.caio)
        self.expect_opens(self.handed_over, [True, False, True], "Bia gave a property to Caio, and does not open it any more")
        self.dora.ok("POST", f"{self.asked}/side-requests/{self.request}/accept")
        self.late_requests = [self.ask(self.bia, self.taken)]
        self.nara.sign_up("Nara")
        self.enter(self.nara)
        self.give(self.for_nara, self.nara)
        request = self.ask(self.nara, self.for_nara, "captor")
        self.dora.ok("POST", f"{self.for_nara}/side-requests/{request}/accept")
        self.late_requests.append(request)
        self.let_the_erasure_of_zilda_wait()

    def give_back(self, terminal, when):
        """The membership of Nara is lost, and the property that was hers waits for her, and for nobody else."""
        def run(gone_back, waiting, what):
            lines = terminal.run(AFTER, GIVE_BACK, "> brokers.sql").split("\n")
            # One for each broker with a property of their own: Bia, Caio and Nara.
            wanted = [f"UPDATE {gone_back}", "UPDATE 0", "UPDATE 0", f"still without their broker|{waiting}"]
            expect(sorted(filter(None, lines)), sorted(wanted), f"{when}, {what}")

        def expect_opens(wanted, what):
            found = [person.call("GET", self.for_nara)[0] == 200 for person in (self.dora, self.bia, self.caio, self.eva)]
            expect(found, [True, False, False, False], f"{when}, of the others only Dora opens the property of Nara")
            expect(self.nara.call("GET", self.for_nara)[0] == 200, wanted, f"{when}, {what}")

        before = self.state()
        old = self.ids[self.nara.name]
        # Only the messages of this time.
        send("http://localhost:8025/api/v1/messages", "DELETE")
        self.eva.sign_in()
        self.enter(self.eva)
        run(0, 1, "nobody gets the property when somebody with another e-mail enters")
        expect(self.state(), before, f"{when}, and nothing changed")
        self.nara.cookies, self.nara.workspace = {}, None
        self.nara.sign_up("Nara", self.nara.email)
        self.enter(self.nara)
        expect_opens(False, "Nara does not get it only by entering again")
        run(1, 0, "the property goes back to Nara")
        expect_opens(True, "Nara opens it")
        run(0, 0, "and the second time nothing changes")
        hers, new = self.for_nara.split("/")[-1], self.ids[self.nara.name]
        wanted = [line.replace(old, new) if line.startswith(hers) else line for line in before]
        expect_that(wanted != before, "the membership of Nara is another one")
        expect(self.state(), wanted, f"{when}, only the property of Nara changed")

    @staticmethod
    def leave(broker):
        version = broker.ok("GET", "/departure-preview")["version"]
        return broker.ok("POST", "/member-departures/start", {"version": version, "current_password": broker.password})["id"]

    def let_bia_leave(self):
        self.departure = self.leave(self.bia)
        fates = psql("SELECT count(*) FILTER (WHERE transferred_at IS NOT NULL), count(*) FILTER (WHERE transferred_at IS NULL), "
                     "(SELECT count(*) FROM properties.side_requests WHERE status = 'open') "
                     "FROM properties.properties WHERE leaving_since IS NOT NULL")
        expect(fates, "1|1|0", "one property left with Bia, another waits for a held deal, and the request of Bia ended")
        self.expect_bia_is_out("before any restore")

    def expect_bia_is_out(self, when):
        self.sign_in()
        self.expect_opens(self.taken, [False, False, False], f"{when}, nobody in the agency opens the property that left")
        self.expect_opens(self.waiting, [True, False, False], f"{when}, only Dora opens the property that waits")
        self.expect_opens(self.without_captor, [True, False, False], f"{when}, the property without a captor stays with the agency")
        listed = [f"/properties/{one['id']}" for one in self.dora.ok("GET", "/properties?status=all&per_page=100")]
        expect((self.taken in listed, self.without_captor in listed), (False, True), f"{when}, the list of the agency does not have it")
        expect([one["id"] for one in self.bia.ok("GET", "/departures")], [self.departure], f"{when}, Bia still has the page of the departure")


class Dashboards:
    """What people arranged for themselves: going back after changes keeps them as they are now, and the plain restore as in the copy."""

    def __init__(self, account, agency):
        self.ana, self.dora, self.bia, self.nara = account.ana, agency.dora, agency.bia, agency.nara
        for person, name in ((self.ana, "Fica"), (self.ana, "Some"), (self.bia, "Da Bia")):
            arrange(person, name)
        self.of_the_copy, self.of_bia = self.of(self.ana), self.of(self.bia)

    @staticmethod
    def of(person):
        return person.ok("GET", "/dashboards")

    def change(self):
        kept, erased = self.of_the_copy
        self.ana.ok("PUT", f"/dashboards/{kept['id']}", {"version": kept["version"], "name": "Fica, com outro nome", "cards": kept["cards"]})
        self.ana.ok("DELETE", f"/dashboards/{erased['id']}")
        arrange(self.ana, "Depois da cópia")
        arrange(self.nara, "Da Nara")
        self.of_now = self.of(self.ana)
        expect([one["name"] for one in self.of_now], ["Fica, com outro nome", "Depois da cópia"], "Ana changed one dashboard, erased another and made a third")

    def expect_them(self, wanted, when):
        for person in (self.ana, self.bia, self.nara):
            person.sign_in()
        expect((self.of(self.ana), self.of(self.bia)), (wanted, self.of_bia), f"{when}, the dashboards of Ana and of Bia are the ones that the guide says")
        expect(self.of(self.nara), [], f"{when}, Nara, whose membership was lost, has none")
        expect(psql("SELECT count(*) FROM dashboards.dashboards"), "3", f"{when}, and nothing of hers is in the database")

    def expect_the_ones_of_who_left(self, when):
        """They stay for a while, as the membership may come back, and nobody opens them."""
        ids = psql(f"SELECT id FROM dashboards.dashboards WHERE workspace_id = '{self.dora.workspace}' ORDER BY created_at").split()
        expect(ids, [one["id"] for one in self.of_bia], f"{when}, the dashboards of Bia, who left, came back with the one from after the copy")
        opens = [person.call("GET", f"/dashboards/{ids[0]}")[0] == 200 for person in (self.bia, self.dora)]
        expect(opens, [False, False], f"{when}, neither Bia nor Dora opens them")


class Delivery:
    """Davi leaves the agency of Dora with four properties, each with one owner and one file. They are named by the owner."""

    def __init__(self, agency):
        self.dora, self.davi = agency.dora, Person()
        self.davi.sign_up("Davi")
        agency.enter(self.davi)
        self.customers, self.properties, self.documents, self.contents = {}, {}, {}, {}
        for name in ("Ugo", "Iris", "Zeca", "Hugo"):
            self.customers[name] = self.davi.customer(f"{name} Inventada", ownership="me")
            address = self.davi.property(self.customers[name], belongs_to="captor")
            self.contents[name] = pdf(f"matricula {name}")
            document = self.davi.upload(f"{address}/documents?kind=registry_record", "matricula.pdf", self.contents[name])
            self.properties[name], self.documents[name] = address.split("/")[-1], document["id"]
        self.id = agency.leave(self.davi)
        self.sign_in()

    def sign_in(self):
        self.dora.sign_in()
        self.davi.sign_in()

    def of(self, *names):
        return f"departure_id = '{self.id}' AND property_id IN ({', '.join(repr(self.properties[name]) for name in names)})"

    def request(self, column, name):
        return f"SELECT {column} FROM customers.departure_requests WHERE departure_id = '{self.id}' AND contact_id = '{self.customers[name]}'"

    def expect_waiting(self, names, what):
        sql = f"SELECT count(*) FROM properties.departure_packages WHERE content IS NOT NULL AND arrived_at IS NULL AND {self.of(*names)}"
        expect(psql(sql), str(len(names)), what)

    def let_the_request_end(self, name):
        """The customer asks the agency, and Davi does not answer."""
        customer = self.customers[name]
        leaves = what_leaves(self.dora.ok("GET", f"/contacts/{customer}/erasure-items"))
        body = {"kind": "erasure", "current_password": self.dora.password, **leaves}
        self.dora.ok("POST", f"/member-departures/{self.id}/customers/{customer}/requests", body)
        expect_from_the_routines(self.request("told_at IS NOT NULL", name), "t", f"Davi is told that {name} asked to be erased")
        psql("UPDATE customers.departure_requests SET created_at = created_at - interval '40 days', told_at = told_at - interval '40 days', "
             f"answer_until = answer_until - 40, answer_at_most = answer_at_most - 40 WHERE contact_id = '{customer}'")
        expect_from_the_routines(self.request("answer", name), "expired", f"the request of {name} ended without an answer")

    def expect_copied(self, names, what):
        sql = f"SELECT count(*) FROM properties.departure_packages WHERE content IS NOT NULL AND {self.of(*self.properties)}"
        expect_from_the_routines(sql, str(len(names)), what)
        self.expect_waiting(names, f"{what}: {', '.join(names)}")

    def expect_arrived(self, names, what):
        sql = ("SELECT count(*) FROM properties.arrivals WHERE package_id IN "
               f"(SELECT id FROM properties.departure_packages WHERE {self.of(*self.properties)})")
        expect_from_the_routines(sql, str(len(names)), what)
        rows = psql(f"SELECT property_id, arrived_as FROM properties.departure_packages WHERE arrived_as IS NOT NULL AND {self.of(*self.properties)}")
        there = dict(row.split("|") for row in rows.split("\n"))
        expect(set(there), {self.properties[name] for name in names}, f"{what}: {', '.join(names)}")
        listed = {one["id"] for one in self.davi.ok("GET", "/properties?status=all&per_page=100")}
        expect(listed, set(there.values()), "Davi has only them in the individual account")
        for name in names:
            address = f"/properties/{there[self.properties[name]]}"
            files = [digest(self.davi.ok("POST", f"{address}/documents/{one['id']}/reveals")["url"])
                     for one in self.davi.ok("GET", f"{address}/documents")]
            missing = self.davi.ok("GET", f"{address}/arrival")["missing_files_count"]
            wanted = ([], 1) if name == "Iris" else ([hashlib.sha256(self.contents[name]).hexdigest()], 0)
            expect((files, missing), wanted, f"the property of {name} has the files it should")
        self.expect_waiting(["Zeca", "Hugo"], "the properties of who got no answer still wait whole, and do not arrive")

    def paths(self, terminal, name):
        """Where the file is outside and in the agency, as the guide shows."""
        shown = terminal.run(AFTER, LOST_FILE, "AS outside", departure_id=self.id, property_id=self.properties[name])
        [outside], [original] = (re.findall(rf"{owner}/\S+", shown) for owner in (self.id, self.dora.workspace))
        return outside, original

    def go_on_without_the_file_of_iris(self, terminal):
        names = {"departure_id": self.id, "property_id": self.properties["Iris"]}
        document = self.documents["Iris"]
        shown = terminal.run(AFTER, LOST_FILE, "lost-property-files show", **names)
        expect_that(f"{document} document outside not copied yet, original missing" in shown, "the command shows the file that nobody has")

        def accept():
            answer = terminal.run(AFTER, LOST_FILE, "lost-property-files accept", **names, who="Operacao", id=document)
            return re.search(r"^decision (\S+)$", answer, re.M)[1]

        terminal.run(AFTER, LOST_FILE, "lost-property-files undo", decision_id=accept())
        psql(f"UPDATE properties.departure_losses SET decided_at = decided_at - interval '25 hours' WHERE id = '{accept()}'")


SITE_OF_CAIO = 'do-caio now t {"format": 1} Do Caio'


class Closed(Account):
    """Ana asks to leave after the copy, and is erased. Every command is of the guide, and what they need is of the list."""

    def __init__(self):
        number = random.randrange(10**7, 10**8)
        self.mark, self.of_a_customer, self.cpf = f"Marca{number}", f"Cliente{number}", new_cpf()
        self.ana, self.caio = Person(), Person()
        for person, name, document in ((self.ana, f"Ana {self.mark}", self.cpf), (self.caio, "Caio", new_cpf())):
            person.sign_up(name, email=f"pessoa.{random.randrange(10**7, 10**8)}@example.com")
            person.ok("POST", "/workspaces", {"name": f"Conta de {name}", "document_type": "cpf", "document": document})
            person.sign_in()
        self.of_ana, self.of_caio = self.ana.workspace, self.caio.workspace
        self.caio_id = self.caio.ok("GET", "/me")["id"]
        invite(self.ana, self.caio)
        # Who takes part in two accounts chooses one after each sign-in.
        self.enter(self.caio, self.of_caio)
        invite(self.caio, self.ana)

        # Ana in the account of Caio, and Caio in hers.
        self.enter(self.ana, self.of_caio)
        self.ana.customer("Rosa Inventada")
        arrange(self.ana, f"Painel {self.mark}")
        self.enter(self.ana, self.of_ana)
        arrange(self.ana, f"Painel {self.of_a_customer}")
        self.enter(self.caio, self.of_ana)
        arrange(self.caio, f"Painel de {self.mark}")
        for person, shade in ((self.caio, 120), (self.ana, 160)):
            sent = {"Content-Type": "application/octet-stream"}
            person.ok("PUT", "/profile/photo", raw=picture(shade), headers=sent)
        self.enter(self.caio, self.of_caio)
        self.removed_later = self.caio.customer("Hugo Inventado")
        arrange(self.caio, "Painel do Caio")

        ana, name = self.ana, self.of_a_customer
        customer = ana.customer(f"Rita {name}")
        house = self.house = ana.property(customer, street=f"Rua {name}", private_notes=f"Nota {name}")
        paper = self.paper = ana.upload(f"/contact-documents?kind=identity&contact_id={customer}", f"rg-{name}.pdf", pdf("rg"))
        record = ana.upload(f"{house}/documents?kind=registry_record", f"matricula-{name}.pdf", pdf("matricula"))
        self.send_photo(f"{house}/photos", 80)
        book = ana.ok("POST", "/finance/books", {"action_id": key(), "name": f"Livro {name}", "kind": "personal"})["id"]
        category = ana.ok("GET", f"/finance/books/{book}/catalog")["categories"][0]["id"]
        ana.ok("POST", f"/finance/books/{book}/entries", {
            "action_id": key(), "payment_method": "pix", "status": "settled", "frequency": "once", "amount": 1_000,
            "date": today(), "description": f"Pago a {name}", "category": category})
        # The two have the same late bill, and while both accounts are open the system writes to each about it.
        self.late_bill(self.ana, book)
        its_book = self.caio.ok("POST", "/finance/books", {"action_id": key(), "name": "Livro", "kind": "personal"})["id"]
        self.late_bill(self.caio, its_book)
        self.age_the_files(paper["id"], record["id"])
        shell("docker", "restart", container("imobflix-api"))
        deploy()
        if self.bills_are_told("before the copy"):
            for person in (self.ana, self.caio):
                expect_that(self.told_of_the_bill(person), f"before the copy, {person.name} gets the e-mail about a late bill")
        self.files_sent = self.files()
        self.photo_of_caio = self.photo()
        expect_that(isinstance(self.photo_of_caio, str), "the photo of Caio opens, and is in the folder of Ana")
        self.choose_a_site(self.of_ana, "da-ana", self.mark)
        self.choose_a_site(self.of_caio, "do-caio", "Do Caio")
        self.wait_for_the_events()
        # In the way that the database writes them.
        self.known = [self.mark, self.of_a_customer, ana.email, ana.phone, self.cpf]
        expect(self.left(), self.known, "the database has the data of Ana and of her customer")

        self.terminal = Terminal()
        self.terminal.folder = f"{WORK}/erase-account"
        os.mkdir(self.terminal.folder, 0o700)
        shutil.copy(f"{ROOT}/docs/ops/erase-account.sql", self.terminal.folder)

    def choose_a_site(self, workspace, address, text):
        """Straight in the database: by the panel it would take a list, a complete profile and a form. The look and the template are the ones to come."""
        site, look = uuid.uuid4(), '{"format": 1, "accent": "blue"}'
        psql("INSERT INTO sites.sites (id, workspace_id, user_id, is_on, headline, accent, look, previous_look, turned_on_at, "
             f"version, created_at, updated_at) SELECT '{site}', workspace_id, user_id, true, '{text}', 'blue', '{{\"format\": 1}}', "
             f"'{look}', now(), 1, now(), now() FROM auth.members WHERE workspace_id = '{workspace}' AND role = 'owner'; "
             f"INSERT INTO sites.addresses VALUES ('{address}', '{site}', '{workspace}', true, now()); "
             f"INSERT INTO sites.templates VALUES ('{uuid.uuid4()}', '{workspace}', '{text}', '{look}', 1, now(), now())")

    def expect_the_sites(self, wanted, reserved, when):
        """Of each address: whether it is the one of now, whether its site is on, why not, and the template."""
        sites = psql("SELECT concat_ws(' ', a.address, CASE WHEN a.is_current THEN 'now' ELSE 'former' END, s.is_on, s.off_reason, s.look, t.name) "
                     "FROM sites.sites s JOIN sites.addresses a ON a.site_id = s.id JOIN sites.templates t ON t.workspace_id = s.workspace_id ORDER BY a.address COLLATE \"C\"")
        expect(sites.split("\n"), wanted, f"{when}, the sites, their look and their templates are the expected ones")
        expect(psql("SELECT count(*) FROM sites.retired_addresses"), reserved, f"{when}, the addresses of who has no account are of nobody else")

    def lose_an_account(self, address):
        """The site of an account made after the copy, of which the restore knows nothing."""
        psql("INSERT INTO sites.sites (id, workspace_id, user_id, is_on, accent, turned_on_at, version, created_at, updated_at) "
             "VALUES (gen_random_uuid(), gen_random_uuid(), gen_random_uuid(), true, 'blue', now(), 1, now(), now())")
        psql(f"INSERT INTO sites.addresses SELECT '{address}', id, workspace_id, true, now() FROM sites.sites s "
             "WHERE NOT EXISTS (SELECT FROM auth.workspaces WHERE id = s.workspace_id)")

    def enter(self, person, workspace):
        person.ok("PUT", "/active-workspace", {"workspace_id": workspace})
        person.workspace = workspace

    def late_bill(self, person, book):
        categories = person.ok("GET", f"/finance/books/{book}/catalog")["categories"]
        [category] = [one["id"] for one in categories if one["name"] == "Essencial"]
        [member] = [one["id"] for one in person.ok("GET", "/members?per_page=100") if one["name"] == person.name]
        person.ok("POST", f"/finance/books/{book}/charges", {
            "action_id": key(), "name": "Conta de luz", "payment_method": "pix", "amount": 1_000, "frequency": "monthly",
            "due_day": 10, "notice_day": 5, "category": category, "responsible": member, "notify": True,
            "paid_until": "2026-01-10"})

    def age_the_files(self, document, record):
        """Every file in the folder of Ana, also the photo of Caio: it stays for being in use, and not for being new."""
        before = self.files()
        sent_a_day_ago("customers.contact_documents", document)
        sent_a_day_ago("properties.documents", record)
        names = {}
        for file in before:
            old_key = file.split(f"/{self.of_ana}/")[1]
            if not old_key.startswith(("property-photos/", "profiles/")):
                continue
            [old] = re.findall(ID, old_key.removeprefix("profiles/")[36 * old_key.startswith("profiles/"):])
            new = names.setdefault(old, str(id_of_a_day_ago()))
            at = f"r/imobflix-private/{self.of_ana}"
            in_storage(container("imobflix-rustfs"), "object", "copy", f"{at}/{old_key}", f"{at}/{old_key.replace(old, new)}")
        for old, new in names.items():
            psql(f"UPDATE properties.photos SET file_id = '{new}' WHERE file_id = '{old}'; "
                 f"UPDATE auth.broker_profiles SET photo_key = replace(photo_key, '{old}', '{new}')")
        for file in before:
            lose(file)
        expect(len(self.files()), len(before), "every file of the account has the age that the cleanup waits for")
        expect(len(names), 3, "the photo of the property and the ones of the two people are among them")

    def files(self):
        return {file for file in bucket() if file.startswith(f"/data/imobflix-private/{self.of_ana}/")}

    def photo(self):
        return digest(self.caio.ok("GET", "/profile")["public"]["photo_url"])

    def left(self):
        dump = self.dump()
        return [known for known in self.known if known in dump]

    def wait_for_the_events(self):
        waiting = "SELECT count(*) FROM kernel.outbox WHERE processed_at IS NULL"
        for _ in range(60):
            if psql(waiting) == "0":
                break
            time.sleep(1)
        expect(psql(waiting), "0", "every event was delivered")

    def account_of_caio(self):
        """Every row, but the place of Ana in it, her dashboard there and the invitations, which change on purpose."""
        tables = psql("SELECT format('%I.%I', c.table_schema, c.table_name) FROM information_schema.columns c "
                      "JOIN information_schema.tables t USING (table_schema, table_name) WHERE c.column_name = 'workspace_id' "
                      "AND t.table_type = 'BASE TABLE' ORDER BY 1").split()
        rows = [f"SELECT '{table} ' || to_jsonb(t)::text FROM {table} t WHERE t.workspace_id = '{self.of_caio}'"
                for table in tables if table != "auth.invitations"]
        rows += [f"SELECT 'auth.workspaces ' || to_jsonb(t)::text FROM auth.workspaces t WHERE t.id = '{self.of_caio}'",
                 f"SELECT 'auth.users ' || to_jsonb(t)::text FROM auth.users t WHERE t.id = '{self.caio_id}'",
                 f"SELECT 'auth.broker_profiles ' || to_jsonb(t)::text FROM auth.broker_profiles t WHERE t.user_id = '{self.caio_id}'"]
        found = sorted(psql(" UNION ALL ".join(rows)).split("\n"))
        place = [row for row in found if row.startswith("auth.members ") and self.person in row]
        hers = [row for row in found if row.startswith("dashboards.dashboards ") and self.mark in row]
        kept = [row for row in found if row not in place + hers]
        expect_that(len(kept) > 5 and len(place) == 1, "the account of Caio has rows, and one is the place of Ana")
        return kept

    def values(self, step):
        instead = {"asked_at=now": f"asked_at='{self.asked_at}'"}
        if step != "close":
            instead["step=close"] = f"step={step}"
        return {"instead": instead, "id": self.person}

    def step(self, step, title=APPLY, refused=False):
        [part] = USED[ACCOUNT, title]
        answer = self.terminal.run(ACCOUNT, title, part, refused=refused, **self.values(step))
        if title == APPLY and not refused:
            expect(answer.strip().split("\n")[-1], "APPLIED", f"`{step}` ended with `APPLIED`")
        return answer

    def at_work(self):
        return self.terminal.run(ACCOUNT, INTERRUPTED, "FROM pg_stat_activity").strip()

    def interrupted(self):
        """An `erase` cut while the database works, followed by the guide until the truth is known. Says whether it was applied."""
        waits = ("SELECT count(*) FROM pg_stat_activity WHERE application_name = 'psql' AND wait_event_type = 'Lock' "
                 "AND query LIKE '%{}%'")
        # The first table stops the script before anything is read or written, and the second one when almost all is erased.
        first, last = Holding("auth.members"), Holding("auth.broker_profiles")
        [part] = USED[ACCOUNT, APPLY]
        running = self.terminal.start(ACCOUNT, APPLY, part, **self.values("erase"))
        expect_soon(waits.format("LOCK TABLE auth.invitations"), "1", "the script waits for its lock")
        expect(self.at_work(), "1", "the guide sees it while it waits for the lock")
        first.release()
        expect_soon(waits.format("DO $$"), "1", "the script is in the middle of the `erase`")
        expect(self.at_work(), "1", "the guide sees it while it erases")
        os.killpg(running.pid, signal.SIGINT)
        try:
            running.wait(timeout=3)
        except subprocess.TimeoutExpired:
            print("Ctrl-C did not end the command: the connection falls", flush=True)
            os.killpg(running.pid, signal.SIGKILL)
            running.wait()
        expect(self.at_work(), "1", "interrupted, the database goes on, and the guide still sees it")
        last.release()
        for _ in range(60):
            if self.at_work() == "0":
                break
            time.sleep(1)
        expect(self.at_work(), "0", "nothing is at work any more")
        shown = self.terminal.run(ACCOUNT, INTERRUPTED, "FROM auth.account_closures", id=self.person)
        header, _, latest = [[cell.strip() for cell in line.split("|")] for line in shown.strip().split("\n")[:3]]
        latest = dict(zip(header, latest))
        expect(latest["user_id"], self.person, "the guide shows the request of Ana")
        was_applied = latest["erased_at"] != ""
        print(f"the interrupted `erase` was {'applied' if was_applied else 'undone'}", flush=True)
        expect(self.left() == [], was_applied, "what the guide shows is what happened")
        return was_applied

    def erase(self, interrupt=False, addresses=1):
        """The preview, and then the step, which touches nothing of Caio."""
        before, there = self.left(), self.account_of_caio()
        answer = self.step("erase", title=SEE, refused=addresses > 0)
        expect("run erase-site first" in answer, addresses > 0, "the preview asks for `erase-site` only while there is a site")
        expect(self.left(), before, "the preview erases nothing")
        expect(self.terminal.run(ACCOUNT, ERASE, "grep -qa erase-site").strip(), "YES", "this version knows the command")
        expect(self.terminal.run(ACCOUNT, ERASE, "}}') erase-site", account=self.account).strip(),
               f"the site is erased: {addresses} addresses that nobody can choose again", "the command of the site works, also with the API stopped")
        if addresses:
            self.step("erase", title=SEE)
        if not (interrupt and self.interrupted()):
            self.step("erase")
        expect(self.account_of_caio(), there, "every row of the account of Caio is as it was")
        expect(self.left(), [], "nothing of Ana nor of her customer is in the whole database")
        self.expect_only_the_dashboard_of_caio("after `erase`")

    def expect_only_the_dashboard_of_caio(self, when):
        expect(psql("SELECT name FROM dashboards.dashboards"), "Painel do Caio",
               f"{when}, the dashboards of the account of Ana, and hers in the one of Caio, are not in the database")

    def leave(self):
        print("\n=== Ana closes her account and is erased", flush=True)
        asking = self.terminal.run(ACCOUNT, WHO, "LEFT JOIN auth.person_events", typed=self.ana.email)
        expect_that(self.ana.phone in asking, "the guide shows the phone of the login of Ana")
        found = self.terminal.run(ACCOUNT, FIND, "FROM auth.users", typed=self.ana.email)
        nobody = self.terminal.run(ACCOUNT, FIND, "FROM auth.users", typed=f"o'neil$(touch {WORK}/ran)`touch {WORK}/ran`@example.com")
        expect_that("(0 rows)" in nobody and not os.path.exists(f"{WORK}/ran"), "an address with a quote and commands is only text")
        # From here on, the list of closed accounts: outside the database.
        [self.person] = re.findall(ID, found)
        self.asked_at = (datetime.now(timezone.utc) - timedelta(days=31)).isoformat(timespec="seconds")
        expect(self.ana.call("POST", "/sessions/refresh")[0], 204, "the session of Ana is renewed while the account is open")
        self.old_session = dict(self.ana.cookies)
        self.step("close", title=SEE)
        expect(self.ana.call("GET", "/me")[0], 200, "the preview closes nothing")
        self.forget_the_messages()
        [self.account, person] = re.findall(ID, self.step("close"))
        expect((self.account, person), (self.of_ana, self.person), "the last lines have what the list needs")
        self.ana.cookies = dict(self.old_session)
        expect(self.ana.call("POST", "/sessions/refresh")[0], 401, "after `close`, the old session is not renewed")
        self.expect_out("after `close`")
        self.wait_for_the_events()
        expect(self.count(), len(self.files_sent), "the guide counts every file of the account")
        self.expect_the_sites(['da-ana now t {"format": 1} ' + self.mark, SITE_OF_CAIO], "0", "before `erase`")
        self.erase(interrupt=True)
        self.expect_the_sites([SITE_OF_CAIO], "1", "after `erase`")
        shell("docker", "restart", container("imobflix-api"))
        deploy()
        self.expect_nothing_left("after `erase`")
        expect(self.caio.call("DELETE", f"/contacts/{self.removed_later}")[0], 200, "Caio changes something after the copy")
        psql("UPDATE sites.addresses SET is_current = false WHERE address = 'do-caio'; INSERT INTO sites.addresses "
             "SELECT 'do-caio-novo', site_id, workspace_id, true, now() FROM sites.addresses WHERE address = 'do-caio'")
        self.lose_an_account("de-davi")

    def bills_are_told(self, when):
        """The e-mail about bills only goes out from 8 h on, in Brasília."""
        is_time = datetime.now(timezone(timedelta(hours=-3))).hour >= 8
        if not is_time:
            print(f"NOT PROVED: {when}, who gets the e-mail about a late bill, because it is not 8 h in Brasília yet", flush=True)
        return is_time

    def told_of_the_bill(self, person):
        return mail_sent(person.email, "Lembrete do Imobflix", "Conta de luz")

    def forget_the_messages(self):
        for to in (self.ana.email, f"55{self.ana.phone}@whatsapp.localhost", self.caio.email):
            query = urllib.parse.urlencode({"query": f'to:"{to}"'})
            expect(send(f"http://localhost:8025/api/v1/search?{query}", "DELETE")[0], 200, "the messages of before are forgotten")

    def messages(self):
        query = urllib.parse.urlencode({"query": f'to:"{self.ana.email}"'})
        return json.loads(send(f"http://localhost:8025/api/v1/search?{query}")[2])["messages"]

    def count(self):
        return int(self.terminal.run(ACCOUNT, ERASE, "-name xl.meta", account=self.account).split()[-1])

    def expect_out(self, when):
        # An answer of 401 may take the cookies away.
        self.ana.cookies = dict(self.old_session)
        expect(self.ana.call("GET", "/me")[0], 401, f"{when}, the old session of Ana does not open")
        status, _ = self.ana.call("POST", "/sign-in", {"email": self.ana.email, "password": self.ana.password})
        expect(status, 401, f"{when}, Ana does not sign in")

    def expect_nothing_left(self, when):
        """With the site open, and once more after the routines of the API started again."""
        for _ in range(30):
            if len(self.files()) == 1:
                break
            time.sleep(1)
        preview = self.step("erase", title=SEE)
        [of_others] = re.findall(r"profile files of other people in the folder, which stay\s*\|\s*(\d+)", preview)
        expect((self.count(), int(of_others)), (1, 1), f"{when}, the folder has exactly the files that the script says")
        self.caio.sign_in()
        expect(self.photo(), self.photo_of_caio, f"{when}, Caio signs in, and that file is the photo of Caio, which opens")
        shell("docker", "restart", container("imobflix-api"))
        deploy()
        time.sleep(20)
        expect(self.left(), [], f"{when}, with the routines running, nothing of Ana is in the whole database")
        expect(len(self.files()), 1, f"{when}, and no file came back")
        expect(self.messages(), [], f"{when}, no e-mail went to Ana")

    def sign_up_again(self, when):
        """The last thing of each way back: from here on the database has the e-mail, the phone and the CPF again."""
        self.forget_the_messages()
        again = Person()
        again.sign_up("Ana", email=self.ana.email, phone=self.ana.phone)
        again.ok("POST", "/workspaces", {"name": "Conta Nova", "document_type": "cpf", "document": self.cpf})
        again.sign_in()
        expect_that(again.workspace not in (None, self.of_ana), f"{when}, the same e-mail, phone and CPF open another account")
        expect([again.ok("GET", path) for path in ("/contacts", "/properties", "/deals")], [[], [], []], "and it is born empty")
        self.forget_the_messages()


class Suspended(Closed):
    """The same accounts, and Ana does not ask to leave: hers is suspended. `account` is all that the list outside the database needs."""

    def __init__(self):
        super().__init__()
        # What `account_of_caio` leaves out: her place in it.
        self.person = self.ana.ok("GET", "/me")["id"]
        self.terminal.folder = f"{WORK}/suspend-account"
        os.mkdir(self.terminal.folder, 0o700)
        shutil.copy(f"{ROOT}/docs/ops/suspend-account.sql", self.terminal.folder)
        found = self.terminal.run(SUSPENSION, FIND_IT, "FROM auth.users", typed=self.ana.email)
        [self.account] = re.findall(ID, found)
        expect(self.account, self.of_ana, "the guide finds the account of Ana, and not the one of Caio where she takes part")
        self.whole, self.of_his_own = self.what_ana_opens(), self.what_caio_opens()
        expect((len(self.whole[0]), len(self.whole[1])), (1, 1), "Ana opens her customer and her property")
        expect_that(isinstance(self.whole[3], str), "and the document of the customer")

    def what_ana_opens(self):
        self.enter(self.ana, self.of_ana)
        lists = [sorted(one["id"] for one in self.ana.ok("GET", path)) for path in ("/contacts", "/properties")]
        return [*lists, self.photos(f"{self.house}/photos"), self.opened(f"/contact-documents/{self.paper['id']}")]

    def what_caio_opens(self):
        self.enter(self.caio, self.of_caio)
        return sorted(one["id"] for one in self.caio.ok("GET", "/contacts")), self.photo()

    def step(self, step):
        """The preview, and then the step, which touches nothing of Caio."""
        instead = {} if step == "suspend" else {"step=suspend": f"step={step}"}
        if not the_site_is_closed():
            self.wait_for_the_events()
        before, there = self.suspended(), self.account_of_caio()
        for title in (SEE_IT, SUSPEND):
            [part] = USED[SUSPENSION, title]
            answer = self.terminal.run(SUSPENSION, title, part, instead=instead, id=self.account)
            if title == SEE_IT:
                expect(self.suspended(), before, f"the preview of `{step}` changes nothing")
        expect(answer.strip().split("\n")[-1], "APPLIED", f"`{step}` ended with `APPLIED`")
        expect(self.suspended(), "t" if step == "suspend" else "f", f"the database says so after `{step}`")
        expect(self.account_of_caio(), there, "every row of the account of Caio is as it was")

    def suspended(self):
        return psql(f"SELECT suspended_at IS NOT NULL FROM auth.workspaces WHERE id = '{self.account}'")

    def expect_shut(self, when):
        for person, name in ((self.ana, "Ana"), (self.caio, "Caio, who takes part in it,")):
            person.sign_in()
            self.enter(person, self.of_ana)
            status, answer = person.call("GET", "/contacts")
            expect((status, answer["error"]["code"]), (403, "account_suspended"), f"{when}, {name} signs in and does not open the account")
        self.enter(self.ana, self.of_caio)
        expect(self.ana.call("GET", "/contacts")[0], 200, f"{when}, Ana opens the account of Caio")
        expect(self.what_caio_opens(), self.of_his_own, f"{when}, Caio opens the same customers in his own, and his photo")

    def lift(self, when):
        self.step("lift")
        expect(self.what_ana_opens(), self.whole, f"{when}, lifting gives Ana the same customer, property, photo and document")


def the_site_is_closed():
    """Also when Caddy is there and answers an error for the API."""
    try:
        return send(f"{SITE}/api/health")[0] != 200
    except OSError:
        return True


class Offer:
    """The house of Ana in the catalogue, with an open request of Dora and an address released to an account that is not here.
    Straight in the database, because production does not open the catalogue yet."""

    def __init__(self, account, agency):
        self.id, self.captor = str(uuid.uuid4()), account.ana.workspace
        house, asker, other = account.house.split("/")[-1], agency.dora.workspace, uuid.uuid4()
        request = f"gen_random_uuid(), gen_random_uuid(), '{self.id}', 1, '{self.captor}'"
        who = "gen_random_uuid(), 'Pessoa Inventada', 'GO-00000', '+5562900000003', 'visit'"
        week = "now(), now() + interval '7 days', 0, 0, 0, 1"
        psql(f"""
            INSERT INTO properties.site_listings (property_id, workspace_id, code_number, is_chosen, is_checked, checked_at,
                checked_by_member_id, seen_photo_ids, source_text_hash, category, guarantees, state, city, district, published_at, changed_at, version)
            SELECT id, workspace_id, code_number, false, true, now(), gen_random_uuid(), '{{}}', sha256('text'), category, '{{}}', state, city,
                district, now(), now(), 1 FROM properties.properties WHERE id = '{house}';
            INSERT INTO properties.catalogue_offers (id, workspace_id, property_id, audience, partners_authorization_id, partners_file_key,
                partners_confirmed_at, partners_confirmed_by_member_id, offered_at, offered_by_member_id, version)
            VALUES ('{self.id}', '{self.captor}', '{house}', 'everyone', '{account.authorization}', 'invented', now(), gen_random_uuid(),
                now(), gen_random_uuid(), 1);
            INSERT INTO catalogue.address_requests (id, action_id, offer_id, property_code, captor_workspace_id, asker_workspace_id,
                asked_by_member_id, asker_name, asker_creci, asker_whatsapp, reason, asked_at, expires_at, reader_epoch, captor_epoch,
                asker_epoch, version, status, answered_at, answered_by_member_id, owner_agreed_version, released_until)
            VALUES ({request}, '{asker}', {who}, {week}, 'open', NULL, NULL, NULL, NULL),
                   ({request}, '{other}', {who}, {week}, 'released', now(), gen_random_uuid(), 1, (now() AT TIME ZONE 'America/Sao_Paulo')::date + 7)""")

    def expect(self, wanted, when):
        """Of the offer: whether it is held and whether it waits for Ana. Then how each request is."""
        offer = f"SELECT concat_ws(' ', held_at IS NOT NULL, restored_from IS NOT NULL) FROM properties.catalogue_offers WHERE id = '{self.id}'"
        requests = f"SELECT status FROM catalogue.address_requests WHERE offer_id = '{self.id}' ORDER BY status"
        expect([psql(offer), *psql(requests).split()], wanted, f"{when}, the offer and its requests are as expected")

    def hold(self, terminal, said):
        shutil.copy(f"{ROOT}/docs/ops/catalogue-hold.sql", terminal.folder)
        look_and_do(terminal, HELD, HOLD, "< catalogue-hold.sql", typed("OFFER", self.id), said)

    def block(self, terminal, said):
        shutil.copy(f"{ROOT}/docs/ops/catalogue-block.sql", terminal.folder)
        look_and_do(terminal, BLOCKED, BLOCK, "< catalogue-block.sql", typed("ACCOUNT", self.captor), said)

    def shut(self, terminal, copied_at):
        shutil.copy(f"{ROOT}/docs/ops/catalogue-after-restore.sql", terminal.folder)
        for ended in (1, 0):
            answer = terminal.run(PLAIN, RESTORE, "< catalogue-after-restore.sql", instead=typed("COPY", copied_at))
            said = f"offers that wait for their captor: 1, requests cancelled: {ended}, addresses ended: {ended}"
            expect(answer.strip().split("\n"), [said, "CHECKED"], "the catalogue comes back shut")


def typed(name, value):
    """In place of the line of the guide that reads it from the keyboard."""
    return {f'"${name}"': f"'{value}'"}


def look_and_do(terminal, guide, title, part, value, said):
    for where, what, last in ((SEE_IT, "ROLLBACK;", "PREVIEW"), (title, part, "APPLIED")):
        answer = terminal.run(guide, where, what, instead=value)
        changed = re.search(r"^what_changed\s*\| (.*?)\s*$", answer, re.M)
        expect((changed and changed[1], answer.strip().split("\n")[-1]), (said, last), f"{guide}, {where}")


def open_again(terminal, account):
    old = dict(account.ana.cookies)
    deploy()
    answer = terminal.run(DEPLOY, CHECK, "AS rewrites_audit")
    expect_that(re.search(r"imobflix_app \| f\s+\| f", answer), "the API has no power over the audit")
    left = Person()
    left.cookies = old
    expect(left.call("GET", "/me")[0], 401, "a session from before the restore does not open")
    account.ana.sign_in()


def lose(file):
    shell("docker", "run", "--rm", "--network", "none", "--volumes-from", container("imobflix-rustfs"), "postgres:18.7", "rm", "-rf", file)


def put_one_file_back(terminal, account):
    """Loses the file of a customer, and takes only it out of the copy, which also has the files of Rui."""
    terminal.folder = f"{BACKUPS}/restored"
    terminal.run(PLAIN, ONE_FILE, USED[PLAIN, ONE_FILE][1], id=account.document)
    with open(f"{terminal.folder}/files-to-put-back.txt", encoding="utf-8") as file:
        [lost] = [f"/data/imobflix-private/{line}" for line in file.read().split()]
    before = bucket()
    expect_that(lost in before, "the guide lists the file of the customer, and only it")
    lose(lost)
    expect(before - bucket(), {lost}, "the file of the customer is lost")
    put_the_listed_back(terminal)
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


def save_the_files(terminal, account):
    late = {f"/data/imobflix-private/{path}" for path in account.sent_late}
    expect(late - bucket(), set(), "the files sent after the copy are still in the storage")
    expect_that("SAVED" in terminal.run(AFTER, OPEN, "> files-<date>.tar").split(), "the files were saved")
    [saved] = glob.glob(f"{terminal.folder}/files-*.tar")
    expect(os.stat(saved).st_mode & 0o777, 0o600, "only root reads the copy of the files")
    return saved


def open_the_saved_files(account, folder, saved):
    """The other machine of the guide: a storage and a database of their own."""
    late = {f"/data/imobflix-private/{path}" for path in account.sent_late}
    expect_erased(late, "the API erased the files sent after the copy")
    machine = Terminal()
    machine.folder = f"{WORK}/another-machine/restored"
    os.makedirs(machine.folder)
    [dump] = glob.glob(f"{folder}/current-*.dump")
    shutil.copy(dump, f"{machine.folder}/imobflix.dump")
    shutil.copy(saved, f"{machine.folder}/rustfs.tar")
    with open(f"{WORK}/panel.env", encoding="utf-8") as panel, open(f"{machine.folder}/rustfs.env", "w", encoding="utf-8") as file:
        file.writelines(line for line in panel if line.startswith(("RUSTFS_ACCESS_KEY=", "RUSTFS_SECRET_KEY=")))
    with open(f"{WORK}/another-machine/backup.env", "w", encoding="utf-8"):
        pass
    machine.run(PLAIN, TEST, "--name restore-pg")
    for path, content in account.sent_late.items():
        found = in_storage("restore-rustfs", "object", "show", f"r/imobflix-private/{path}")
        expect_that(found == content, f"the copy gives back {path.split('/')[1]}, the same as it was sent")
        key_there = path.split("/", 1)[1]
        rows = shell("docker", "exec", "restore-pg", "psql", "-U", "imobflix", "-Atc",
                     f"SELECT file_name FROM customers.contact_documents WHERE storage_key = '{key_there}' "
                     f"UNION ALL SELECT file_name FROM properties.documents WHERE storage_key = '{key_there}'")
        expect_that(rows.strip(), "and the database of step 4 says whose it is")
    machine.run(PLAIN, TEST, "docker rm -fv restore-pg")


def restore_beside(terminal, copy, name):
    """Steps 1 to 5 of the guide, in a new folder."""
    folder = terminal.folder = f"{WORK}/{name}"
    os.mkdir(folder, 0o700)
    terminal.run(AFTER, CLOSE, "docker stop")
    expect_that(the_site_is_closed(), "the site is closed")
    shutil.copy(f"{ROOT}/docs/ops/restore-keep.sql", folder)
    terminal.run(AFTER, COPY, "pg_dump")
    get_beside(terminal, copy, folder)
    terminal.folder = folder
    expect_that("Archive created at" in terminal.run(AFTER, BESIDE, "pg_restore -l"), "the copy says its date")
    terminal.run(AFTER, BESIDE, "ALTER DATABASE imobflix RENAME TO imobflix_before")
    return folder


def keep(terminal):
    answer = terminal.run(AFTER, KEEP, "restore-keep.sql")
    expect(("ERROR" in answer, answer.strip().split("\n")[-1]), (False, "APPLIED"), "step 6 ended with `APPLIED` and no `ERROR`")
    expect_that(re.search(r"^\s*lost\s*\|", answer, re.M) and re.search(r"^\s*request\s*\|", answer, re.M), "step 6 showed the two lists")
    return answer


def lost_in(answer):
    """The first list of step 6: what, and its id."""
    rows = re.search(r"^\s*lost\s*\|\s*id\s*\n[-+]+\n(.*?)\(\d+ rows?\)", answer, re.M | re.S)[1]
    return [tuple(part.strip() for part in row.split("|")) for row in rows.strip().split("\n") if row]


def go_back_after_changes(terminal, account, agency, copy, offer):
    print("\n=== Go back after people used the new version", flush=True)
    changed = agency.state()
    expect(agency.confirmed(), 1, "what was confirmed before is still there")
    folder = restore_beside(terminal, copy, "step-4")
    expect(agency.confirmed(), 1, "the copy has what was confirmed too")
    lost = lost_in(keep(terminal))
    of_nara = "property of a broker whose membership was lost"
    expect({what for what, _ in lost} - {"rule accepted by a membership that was lost"},
           {"person signed up after the backup", "membership to invite again", of_nara}, "the first list has only what is of Nara")
    expect([id for what, id in lost if what == of_nara], [agency.for_nara.split("/")[-1]], "and her property")
    expect(agency.confirmed(), 0, "nothing is confirmed any more")
    offer.expect(["t f", "cancelled", "ended"], "after step 6")
    offer.hold(terminal, "nothing: it was already held")
    terminal.run(AFTER, KEEP, "REVOKE CONNECT ON DATABASE imobflix_before")
    put_one_file_back(terminal, account)
    terminal.folder = folder
    saved = save_the_files(terminal, account)
    open_again(terminal, account)
    open_the_saved_files(account, folder, saved)
    take_one_file_out(terminal, account)

    when = "after going back"
    account.images = account.images_now
    account.expect_no_trace_of_rui(when)
    expect_erased(account.photos_of_rui, f"{when}, no photo of Rui is in the storage")
    expect(account.ana.ok("GET", f"/contacts/{account.rui}")["name"], "Pessoa removida", f"{when}, Rui stays anonymized")
    expect_that(account.ana.ok("GET", account.gone)["anonymized_at"], f"{when}, the property of Rui stays empty")
    account.expect_files(when)
    account.expect_price(45_000_000, f"{when}, the newest price is in force")
    account.expect_reservation("deal_ended", None, when)
    expect(account.rental_now()["state"], "ended", f"{when}, the rental stays ended")
    account.expect_months([(0, 0), (150_000, 90_000)], when)
    account.expect_fees([("2026-01", 25_000), ("2026-02", 10_000)], f"{when}, with the discarded one waiting again")
    account.expect_template("Contrato de agora", when)
    account.expect_creci("suspended", when)
    if HAS_DEVELOPMENTS:
        expect(account.ana.call("POST", f"{account.erased_file}/reveals")[0], 404, f"{when}, the erased file of a development stays erased")
    status, answer = account.anonymize(account.olga, "Olga Inventada")
    expect((status, answer and answer["error"]["code"]), (409, "retention_period"), f"{when}, the ended rental still holds the owner")
    expect(account.ana.call("GET", f"/contacts/{account.late}")[0], 404, f"{when}, a customer from after the copy is lost, as the guide says")

    agency.sign_in()
    agency.expect_state(terminal, changed, f"{when}, whose each property is and every request are as they were")
    agency.expect_opens(agency.handed_over, [True, False, True], f"{when}, Caio still looks after the property, and Bia does not open it")
    agency.expect_request("accepted", when)
    expect(agency.zilda_waits(), agency.waits_since, f"{when}, the erasure of Zilda waits since the same moment")
    agency.expect_zilda_is_there(when)
    agency.give_back(terminal, when)

    terminal.run(AFTER, OPEN, "rm -r /opt/imobflix-backup/restored")
    terminal.run(AFTER, OPEN, "DROP DATABASE <name>", name="imobflix_before")


def names_of_databases():
    return set(psql("SELECT datname FROM pg_database WHERE datname LIKE 'imobflix%'", "postgres").split())


def refuse_a_version_without(terminal, account, agency, copy):
    """The version of the backup has no place for what the agency did, nor for who is barred: step 6 applies nothing, and the guide says how to go back."""
    print("\n=== Go back to a version without the tables of an agency", flush=True)
    wanted = agency.state()
    account.expect_creci("suspended", "before going back")
    restore_beside(terminal, copy, "step-4-refused")
    for table, columns, message in (
        ("properties.departure_properties", ("leaving_since", "transferred_at"), "a property left an agency with its broker"),
        ("properties.side_requests", ("belongs_to", "captor_member_id"), "an agency has properties"),
        # The last one: the script looks at it before the others.
        ("auth.creci_checks", (), "a CRECI is barred"),
    ):
        psql(f"DROP TABLE {table}")
        for column in columns:
            psql(f"ALTER TABLE properties.properties DROP COLUMN {column} CASCADE")
        answer = terminal.run(AFTER, KEEP, "restore-keep.sql", refused=True)
        expect((f"ERROR:  {message}" in answer, "APPLIED" in answer), (True, False), f"step 6 stops: {message}")
        expect(psql("SELECT to_regnamespace('was_properties') IS NULL"), "t", "and nothing of it was applied")
    expect_that("imobflix_before" in terminal.run(AFTER, KEEP, "psql -U imobflix -d postgres -l"), "the database put aside is on the list")
    terminal.run(AFTER, KEEP, "RENAME TO imobflix_failed_", day=f"{datetime.now():%d%m}", time=f"{datetime.now():%H%M}")
    terminal.run(AFTER, KEEP, "ALTER DATABASE imobflix_before RENAME TO imobflix'")
    expect_that("imobflix_before" not in names_of_databases(), "the database put aside has its name back")
    expect(agency.state(), wanted, "and is as it was")


def go_back_after_a_departure(terminal, account, agency, copy):
    print("\n=== Go back after a broker left the agency", flush=True)
    wanted = agency.state()
    marked = psql("UPDATE customers.departure_contacts SET items_told_on = current_date "
                  f"WHERE contact_id = '{agency.saulo}' AND left_at IS NOT NULL")
    expect(marked, "UPDATE 1", "Saulo left with Bia, and waits to be confirmed again")
    # In the database: the site is still closed by the way back before this one.
    waits = f"SELECT status, items_since IS NULL AND items_told_on IS NULL FROM customers.erasure_requests WHERE id = '{agency.erasure}'"
    expect((agency.confirmed(), psql(waits)), (1, "open|t"), "the new request about Zilda has what was confirmed, and does not wait")
    restore_beside(terminal, copy, "step-4-departure")
    expect_that("of a broker who left, " not in keep(terminal), "nothing of who left was lost")
    expect(agency.confirmed(), 0, "nothing is confirmed any more")
    terminal.run(AFTER, KEEP, "REVOKE CONNECT ON DATABASE imobflix_before")
    open_again(terminal, account)

    when = "after going back with Bia out"
    agency.expect_state(terminal, wanted, f"{when}, what left, what waits and every request are as they were")
    agency.expect_bia_is_out(when)
    agency.expect_request("accepted", when)
    agency.give(agency.without_captor, agency.caio)
    agency.expect_opens(agency.without_captor, [True, False, True], f"{when}, Dora chooses who looks after what Bia left")
    listed = agency.dora.ok("GET", "/member-departures/erasures-to-confirm")
    expect([one["contact_id"] for one in listed], [agency.saulo], f"{when}, Saulo, who left with Bia, still waits to be confirmed again")
    agency.expect_zilda_is_there(when)
    agency.confirm_zilda_again(when)
    account.expect_no_trace_of_rui(when)
    account.expect_files(when)
    account.expect_creci("suspended", when)

    terminal.run(AFTER, OPEN, "rm -r /opt/imobflix-backup/restored")
    aside = names_of_databases() - {"imobflix"}
    expect(len(aside), 3, "the two that failed and the one of before are put aside")
    for name in sorted(aside):
        terminal.run(AFTER, OPEN, "DROP DATABASE <name>", name=name)


def use_this_copy(copy):
    """The ID of the copy, in the place of `<id>`."""
    text, commands = GUIDES[PLAIN][RESTORE]
    GUIDES[PLAIN][RESTORE] = (text, [re.sub(r"(\./backup\.sh restore) \S+", rf"\1 {copy}", command) for command in commands])


def put_the_copy_in_place(terminal, copy):
    """Steps 1 to 4 of the guide, until who was erased is hidden. The answer is who was."""
    get_the_copy(terminal, copy)
    terminal.run(PLAIN, RESTORE, "docker stop <api container>")
    expect_that("imobflix_before" not in terminal.run(PLAIN, RESTORE, "psql -U imobflix -d postgres -l"), "no restore was started before")
    terminal.run(PLAIN, RESTORE, "ALTER DATABASE imobflix RENAME TO imobflix_before")
    terminal.run(PLAIN, RESTORE, "pg_restore")
    return terminal.run(PLAIN, RESTORE, "> hide.sql").strip().split("\n")


def stop_a_restore_after_a_departure(terminal, agency, copy):
    print("\n=== Restore a copy that does not know that a broker left", flush=True)
    wanted = agency.state()
    expect(put_the_copy_in_place(terminal, copy)[-1], "CHECKED", "step 4 ended with `CHECKED`")
    left = terminal.run(PLAIN, RESTORE, "> departures.sql").split()
    expect_that(f"copy|{agency.dora.workspace}|{agency.departure}" in left, "step 4 says that somebody `left after the copy`: stop")
    listed = terminal.run(PLAIN, RESTORE, "psql -U imobflix -d postgres -l")
    expect_that("imobflix_before" in listed, "both databases are there")
    terminal.run(PLAIN, RESTORE, "RENAME TO imobflix_failed_")
    terminal.run(PLAIN, RESTORE, "ALTER DATABASE imobflix_before RENAME TO imobflix'")
    expect(agency.state(), wanted, "what was there is back, as it was")


def keep_off_the_air(terminal, account):
    """The copy gives the CRECI back, and what the guide says to do before the site opens takes it out again."""
    account.expect_creci("approved", "in the copy")
    postgres = {'"$P"': container("imobflix-postgres")}
    listed = terminal.run(CRECI, OFF_THE_AIR, "c.barred_at AT TIME ZONE", instead={**postgres, "-d imobflix <<": "-d imobflix_before <<"})
    expect(re.findall(ID, listed), [account.ana_id], "the database put aside says who is off the air")
    instead = {**postgres, "OFF='<id>,<id>'": f"OFF='{account.ana_id}'", "TEAM='<id>'": f"TEAM='{key()}'"}
    answer = terminal.run(CRECI, AFTER_A_RESTORE, "echo APPLIED", instead=instead)
    expect(("off the air" in answer, answer.strip().split("\n")[-1]), (True, "APPLIED"), "Ana is off the air before the site opens")


def restore_the_copy(terminal, account, agency, copy, copied_at, offer):
    print("\n=== Restore, with the files lost too", flush=True)
    changed = agency.state()
    make_a_copy()
    storage = container("imobflix-rustfs")
    shell("docker", "run", "--rm", "--network", "none", "--volumes-from", storage, "postgres:18.7", "find", "/data/imobflix-private", "-mindepth", "1", "-delete")
    expect(bucket(), set(), "the files are lost")

    hidden = put_the_copy_in_place(terminal, copy)
    of_nara = f"broker not in the copy|{agency.dora.workspace}|{agency.for_nara.split('/')[-1]}"
    expect(hidden, [f"{account.ana.workspace}|{account.rui}", of_nara, "CHECKED"], "step 4 hid only Rui, showed the property of Nara, and ended with `CHECKED`")
    expect(agency.confirmed(), 1, "the copy has what was confirmed")
    expect(terminal.run(PLAIN, RESTORE, "for database in imobflix_before imobflix").split(), ["t|t|t", "t|t|t"], "both versions have properties, photos and what an agency has")
    expect(terminal.run(PLAIN, RESTORE, "> departures.sql").split(), ["CHECKED"], "nobody left an agency")
    terminal.run(PLAIN, RESTORE, "> terms-acceptances-")
    [proof] = [name for name in os.listdir(terminal.folder) if name.startswith("terms-acceptances-")]
    with open(f"{terminal.folder}/{proof}", encoding="utf-8") as file:
        expect_that(account.ana.email in file.read(), "the proof of who accepted the terms was saved")
    terminal.run(PLAIN, RESTORE, "UPDATE auth.sessions")
    expect(terminal.run(PLAIN, REQUESTS, "DO $$ BEGIN").split(), ["DO"], "the requests to erase and the chat answered `DO`")
    waits = f"SELECT status, items_since IS NULL AND items_told_on IS NULL FROM customers.erasure_requests WHERE id = '{agency.erasure}'"
    expect((agency.confirmed(), psql(waits)), (0, "cancelled|t"), "the request about Zilda is cancelled, does not wait, and nothing is confirmed any more")
    terminal.run(PLAIN, REQUESTS, "SELECT DISTINCT u.email")
    terminal.run(PLAIN, REQUESTS, "SELECT w.name AS agency")
    offer.expect(["f f", "open", "released"], "in the copy")
    offer.shut(terminal, copied_at)
    offer.hold(terminal, "held now")
    offer.block(terminal, "blocked now")
    offer.expect(["t t", "cancelled", "ended"], "before the site opens")
    keep_off_the_air(terminal, account)
    terminal.run(PLAIN, ONE_FILE, "-d imobflix_before -At > files-to-put-back.txt")
    expect(os.path.getsize(f"{terminal.folder}/files-to-put-back.txt"), 0, "no file left the bucket, as nobody left an agency")
    put_every_file_back(terminal)
    made = terminal.run(PLAIN, RESTORE, "UPDATE properties.photos").strip()
    expect_that(re.fullmatch(r"UPDATE [1-9]\d*", made), "the photos are to be made again from their originals")
    open_again(terminal, account)
    for album in account.albums.values():
        account.wait_for_photos(album)

    when = "after the plain restore"
    ana = account.ana
    expect(ana.call("GET", f"/contacts/{account.rui}")[0], 404, f"{when}, Rui does not open")
    expect(ana.call("GET", account.gone)[0], 404, f"{when}, the property of Rui does not open")
    account.images["photos of a property"] = account.images["photos of a property"][:1]
    if HAS_DEVELOPMENTS:
        account.files["file of a development"] = account.erased_file
    account.expect_files(when)
    account.expect_price(40_000_000, f"{when}, the price of the copy is in force, as the guide says")
    expect(account.rental_now()["state"], "in_force", f"{when}, the rental is in force again, as the guide says")
    account.expect_months([(0, 225_000), (250_000, 0)], when)
    account.expect_fees([("2026-01", 25_000)], when)
    account.expect_template("Contrato da cópia", when)
    account.expect_creci("suspended", when)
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
    account.expect_reservation("deal_ended", None, "after step 8")
    photos = f"SELECT count(*) FROM properties.photos WHERE property_id = '{account.gone.split('/')[-1]}'"
    expect(psql(photos), "0", "after step 8, no photo of Rui is in the database")
    print(f"NOT PROVED: {len(account.photos_of_rui & bucket())} files of photos of Rui wait for the hourly routine of the API", flush=True)
    account.expect_files("after step 8")

    agency.sign_in()
    kept = [line for line in changed if not any(request in line for request in agency.late_requests)]
    expect(len(kept), len(changed) - 2, "two requests to change side were made after the copy")
    agency.expect_state(terminal, kept, f"{when}, whose each property is and every answer are as they were, and only the later requests are lost")
    agency.expect_opens(agency.handed_over, [True, False, True], f"{when}, Caio still looks after the property, and Bia does not open it")
    agency.expect_request("accepted", when)
    agency.expect_zilda_is_there(when)
    agency.ask_to_erase_zilda()
    agency.give_back(terminal, when)

    terminal.folder = WORK
    terminal.run(PLAIN, RESTORE, "rm -r /opt/imobflix-backup/restored")
    terminal.run(PLAIN, RESTORE, "DROP DATABASE imobflix_before")


def new_copy(is_whole=True):
    make_a_copy(is_whole)
    copy, _ = newest_copy()
    use_this_copy(copy)
    return copy


def restore_before_the_properties_are_copied(terminal, account, delivery):
    """A plain restore stops when a property was copied, so this one comes before."""
    print("\n=== Restore, with somebody who asked to be erased after the copy and got no answer", flush=True)
    copy = new_copy()
    delivery.let_the_request_end("Zeca")
    expect(put_the_copy_in_place(terminal, copy)[-1], "CHECKED", "step 4 ended with `CHECKED`")
    left = terminal.run(PLAIN, RESTORE, "> departures.sql").strip().split("\n")
    expect((left[-1], [line for line in left if line.startswith("left after the copy")]), ("CHECKED", []), "nobody left after the copy")
    asked = f"not erased yet, asked in the agency|{delivery.dora.workspace}|{delivery.customers['Zeca']}"
    expect_that(asked in left, "the guide shows who asked in the agency")
    expect(psql(delivery.request("answer", "Zeca")), "expired", "the request came back, and nobody answered it")
    terminal.run(PLAIN, RESTORE, "UPDATE auth.sessions")
    expect(terminal.run(PLAIN, REQUESTS, "DO $$ BEGIN").split(), ["DO"], "the requests to erase and the chat answered `DO`")
    open_again(terminal, account)
    delivery.sign_in()
    terminal.folder = WORK
    terminal.run(PLAIN, RESTORE, "rm -r /opt/imobflix-backup/restored")
    terminal.run(PLAIN, RESTORE, "DROP DATABASE imobflix_before")


def deliver_the_properties(terminal, delivery):
    """The answer is the copy of before anything arrived, and where the file of Ugo was in it."""
    print("\n=== Deliver the properties of who left", flush=True)
    key_of_iris = psql(f"SELECT workspace_id || '/' || storage_key FROM properties.documents WHERE id = '{delivery.documents['Iris']}'")
    lose(f"/data/imobflix-private/{key_of_iris}")
    turn("DEPARTURE_PACKAGES_ENABLED", "true")
    delivery.expect_copied(["Ugo", "Zeca", "Hugo"], "the ones with every file are copied, also without an answer to the request")
    of_iris = f"Imóvel: {delivery.properties['Iris']}"
    expect(mail_sent("operation@example.com", "Falta arquivo de imóvel", of_iris), of_iris, "the operation is told of the one that waits")
    delivery.go_on_without_the_file_of_iris(terminal)
    delivery.expect_copied(["Ugo", "Iris", "Zeca", "Hugo"], "a day after the decision the other one is copied")
    outside, original = delivery.paths(terminal, "Ugo")

    turn("DEPARTURE_PACKAGES_ENABLED", "false")
    deploy()
    body = {"name": "Conta do Davi", "document_type": "cpf", "document": new_cpf()}
    delivery.davi.ok("POST", "/workspaces", body)
    delivery.davi.sign_in()
    copy = new_copy(is_whole=False)
    delivery.let_the_request_end("Hugo")
    turn("DEPARTURE_PACKAGES_ENABLED", "true")
    delivery.expect_arrived(["Ugo", "Iris"], "the properties arrive")
    for file in (outside, original):
        lose(f"/data/imobflix-private/{file}")
    psql(f"UPDATE properties.departure_properties SET original_erased_at = now() WHERE {delivery.of('Ugo')}")
    return copy, outside


def go_back_before_the_arrival(terminal, account, delivery, copy, outside):
    print("\n=== Go back to before the properties arrived", flush=True)
    turn("DEPARTURE_PACKAGES_ENABLED", "false")
    restore_beside(terminal, copy, "step-4-packages")
    listed = [id for what, id in lost_in(keep(terminal)) if what == "file of a property that arrives again, to put back"]
    expect(len(listed), 1, "step 6 lists the file of Ugo, to put back")
    delivery.expect_waiting(["Zeca", "Hugo"], "the properties of who got no answer are kept whole")
    terminal.run(AFTER, KEEP, "REVOKE CONNECT ON DATABASE imobflix_before")

    terminal.folder = f"{BACKUPS}/restored"
    terminal.run(PLAIN, ONE_FILE, "customers.contact_documents d WHERE d.id IN", id=listed[0])
    terminal.run(PLAIN, ONE_FILE, "FROM properties.departure_package_files f", id=listed[0])
    with open(f"{terminal.folder}/files-to-put-back.txt", encoding="utf-8") as file:
        expect(file.read().split(), [outside], "the guide finds where it was, and only it")
    before = bucket()
    put_the_listed_back(terminal)
    expect(bucket() - before, {f"/data/imobflix-private/{outside}"}, "only the file of Ugo is back")

    open_again(terminal, account)
    delivery.sign_in()
    turn("DEPARTURE_PACKAGES_ENABLED", "true")
    delivery.expect_arrived(["Ugo"], "the property of Ugo arrives again")
    # It is copied again from the agency, and the decision was only about the first copy.
    delivery.go_on_without_the_file_of_iris(terminal)
    delivery.expect_arrived(["Ugo", "Iris"], "and the one of Iris, decided again")

    terminal.folder = WORK
    terminal.run(AFTER, OPEN, "rm -r /opt/imobflix-backup/restored")
    terminal.run(AFTER, OPEN, "DROP DATABASE <name>", name="imobflix_before")


def go_back_after_changes_with_ana_erased(terminal, closed, copy):
    print("\n=== Go back after people used the new version, with an account erased since the copy", flush=True)
    restore_beside(terminal, copy, "step-4-account")
    keep(terminal)
    expect(terminal.run(AFTER, KEEP, "grep -qa reserve-site-addresses").strip(), "YES", "this version knows the command")
    expect(terminal.run(AFTER, KEEP, "}}') reserve-site-addresses").strip(), "RESERVED: 1 addresses that nobody can choose again",
           "the address of an account that was lost is reserved, with the API stopped")
    terminal.run(AFTER, KEEP, "REVOKE CONNECT ON DATABASE imobflix_before")

    is_erased = f"SELECT erased_at IS NOT NULL FROM auth.account_closures WHERE user_id = '{closed.person}'"
    expect(psql(is_erased), "t", "the database says that Ana was already erased")
    # The script keeps the person as they are now, already emptied. The rest comes from the copy.
    came_back = closed.left()
    expect({closed.of_a_customer, closed.cpf} - set(came_back), set(), "the copy brought back the customer and the CPF of the account")
    closed.expect_only_the_dashboard_of_caio("after step 6")
    answer = closed.step("close", refused=True)
    expect_that("the account is already closed" in answer, "`close` says that there is nothing to repeat")
    psql("UPDATE kernel.outbox SET processed_at = NULL WHERE id = "
         f"(SELECT id FROM kernel.outbox WHERE workspace_id = '{closed.account}' ORDER BY occurred_at DESC LIMIT 1)")
    whole = [line for line in closed.dump().split("\n") if not line.startswith("\\")]
    answer = closed.step("erase", refused=True)
    expect_that("an event of the account was not delivered yet" in answer, "`erase` says what holds the data")
    expect_that([line for line in closed.dump().split("\n") if not line.startswith("\\")] == whole, "and nothing changed")

    # The guide lets the site open, because the account is closed. As on another day, nobody was told of the bills yet.
    when = "after going back"
    bills = f"SELECT count(*) FROM finance.recurring_charges WHERE workspace_id = '{closed.account}' AND notify AND is_active"
    expect(psql(bills), "1", f"{when}, the late bill of Ana is back, active and with its notice")
    psql("DELETE FROM finance.charge_emails")
    closed.forget_the_messages()
    open_again(terminal, SimpleNamespace(ana=closed.caio))
    if closed.bills_are_told(when):
        expect_that(closed.told_of_the_bill(closed.caio), f"{when}, Caio gets the e-mail about the late bill")
        # The accounts are read one after the other, in no order that matters here.
        time.sleep(20)
        expect(closed.messages(), [], f"{when}, with the data back and the site open, no e-mail went to Ana")
    closed.expect_out(when)
    closed.wait_for_the_events()
    expect(closed.left(), came_back, f"{when}, the data is still there until `erase`")
    expect(closed.caio.call("GET", f"/contacts/{closed.removed_later}")[0], 404, f"{when}, what Caio removed after the copy stays removed")
    # The guide brings the sites of now, and the one of Ana was already erased.
    sites = [SITE_OF_CAIO.replace("now", "former"), SITE_OF_CAIO.replace("caio", "caio-novo")]
    closed.expect_the_sites(sites, "2", when)
    closed.erase(addresses=0)
    closed.expect_nothing_left(when)
    closed.sign_up_again(when)

    terminal.folder = WORK
    terminal.run(AFTER, OPEN, "rm -r /opt/imobflix-backup/restored")
    terminal.run(AFTER, OPEN, "DROP DATABASE <name>", name="imobflix_before")


def restore_with_ana_erased(terminal, closed, copy):
    print("\n=== Restore, with the files lost too, and an account erased since the copy", flush=True)
    closed.lose_an_account("de-elisa")
    storage = container("imobflix-rustfs")
    shell("docker", "run", "--rm", "--network", "none", "--volumes-from", storage, "postgres:18.7", "find", "/data/imobflix-private", "-mindepth", "1", "-delete")
    expect(bucket(), set(), "the files are lost")
    expect(put_the_copy_in_place(terminal, copy)[-1], "CHECKED", "step 4 ended with `CHECKED`")
    expect(terminal.run(PLAIN, RESTORE, "> departures.sql").split(), ["CHECKED"], "nobody left an agency")
    terminal.run(PLAIN, RESTORE, "UPDATE auth.sessions")
    expect(terminal.run(PLAIN, REQUESTS, "DO $$ BEGIN").split(), ["DO"], "the requests to erase and the chat answered `DO`")

    expect(closed.left(), closed.known, "the copy brought all the data of Ana back")
    login = (f"SELECT (SELECT deleted_at IS NULL FROM auth.users WHERE id = '{closed.person}'), "
             f"(SELECT count(*) FROM auth.account_closures WHERE user_id = '{closed.person}')")
    expect(psql(login), "t|0", "with the login open, and nothing says that the account was closed")
    [account, _] = re.findall(ID, closed.step("close"))
    expect(account, closed.account, "`close` finds the account, which step 4 left without its owner")
    lost = "address of a lost account"
    for reserved in (1, 0):
        expect(terminal.run(PLAIN, ADDRESSES, "> site-addresses.sql").strip().split("\n"), [lost, "CHECKED"], "the guide shows the address of who was lost")
        expect(terminal.run(PLAIN, ADDRESSES, "grep -qa reserve-site-addresses").strip(), "YES", "this version knows the command")
        expect(terminal.run(PLAIN, ADDRESSES, "}}') reserve-site-addresses").strip(),
               f"RESERVED: {reserved} addresses that nobody can choose again", "and reserves it, with the API stopped")
    off = 'f restore {"format": 1}'
    sites = [f"do-caio now {off} Do Caio", f"do-caio-novo former {off} Do Caio"]
    closed.expect_the_sites([f"da-ana now {off} {closed.mark}", *sites], "3", "after the plain restore")
    closed.erase()
    closed.expect_the_sites(sites, "3", "after the plain restore and `erase`")
    put_every_file_back(terminal)
    expect(closed.files(), closed.files_sent, "the copy brought every file of the account back")

    when = "after the plain restore"
    open_again(terminal, SimpleNamespace(ana=closed.caio))
    closed.expect_out(when)
    closed.expect_nothing_left(when)
    closed.sign_up_again(when)

    terminal.folder = WORK
    terminal.run(PLAIN, RESTORE, "rm -r /opt/imobflix-backup/restored")
    terminal.run(PLAIN, RESTORE, "DROP DATABASE imobflix_before")


def go_back_with_an_account_suspended(terminal, held, copy):
    print("\n=== Go back after people used the new version, with an account suspended since the copy", flush=True)
    restore_beside(terminal, copy, "step-4-suspended")
    expect(held.suspended(), "f", "the copy does not know about the suspension")
    keep(terminal)
    terminal.run(AFTER, KEEP, "REVOKE CONNECT ON DATABASE imobflix_before")
    expect((held.suspended(), the_site_is_closed()), ("t", True), "the account is suspended before the site opens")
    open_again(terminal, SimpleNamespace(ana=held.caio))
    held.expect_shut("after going back")
    held.lift("after going back")
    throw_away_the_database_of_before(terminal, AFTER, OPEN)


def go_back_to_before_the_column(terminal, held, copy):
    """The database restored has no place for the suspension, and the version that goes on the air creates it."""
    print("\n=== Go back to a copy from before an account could be suspended", flush=True)
    restore_beside(terminal, copy, "step-4-no-column")
    psql("ALTER TABLE auth.workspaces DROP COLUMN suspended_at")
    [version] = re.findall(r"(\d+)_suspended_accounts\.sql", " ".join(glob.glob(f"{ROOT}/backend/crates/auth/migrations/*")))
    expect(psql(f"DELETE FROM auth._sqlx_migrations WHERE version = {version}"), "DELETE 1", "the copy is from before the migration")
    answer = terminal.run(AFTER, KEEP, "restore-keep.sql", refused=True)
    expect(("ERROR:  an account is suspended" in answer, "APPLIED" in answer), (True, False), "step 6 stops: an account is suspended")
    expect(psql("SELECT to_regnamespace('was_auth') IS NULL"), "t", "and nothing of it was applied")

    listed = re.findall(ID, terminal.run(AFTER, HAS_NO_PLACE, "SELECT id, suspended_at"))
    expect(listed, [held.account], "the guide shows which account it is")
    expect(terminal.run(AFTER, HAS_NO_PLACE, "SET suspended_at = NULL").strip(), "UPDATE 1", "it is lifted in the database put aside")
    keep(terminal)
    terminal.run(AFTER, KEEP, "REVOKE CONNECT ON DATABASE imobflix_before")

    terminal.run(AFTER, HAS_NO_PLACE, "imobflix_app NOLOGIN")
    deploying = subprocess.Popen(compose_command(*DEPLOYED))
    column = ("SELECT count(*) FROM pg_attribute WHERE attrelid = 'auth.workspaces'::regclass AND attname = 'suspended_at' "
              "AND NOT attisdropped")
    expect_later(lambda: psql(column), "1", "the Deploy creates the column")

    def state(service, what):
        return shell("docker", "inspect", "-f", what, container(service)).strip()

    expect_later(lambda: state("imobflix-migrate", "{{.State.Status}} {{.State.ExitCode}}"), "exited 0", "`imobflix-migrate` stops with 0")
    expect_later(lambda: int(state("imobflix-api", "{{.RestartCount}}")) > 0, True, "the API starts, and cannot enter the database")
    expect((held.suspended(), the_site_is_closed()), ("f", True), "the account is open in the database, and the site is still closed")
    expect(terminal.run(AFTER, HAS_NO_PLACE, "SELECT rolcanlogin").strip(), "f", "the guide shows why the site does not open")
    held.step("suspend")
    expect_that(the_site_is_closed(), "the account is suspended before the site opens")
    terminal.run(AFTER, HAS_NO_PLACE, "imobflix_app LOGIN")
    expect(terminal.run(AFTER, HAS_NO_PLACE, "SELECT rolcanlogin").strip(), "t", "and that the API may enter again")
    try:
        ended = deploying.wait(timeout=300)
    except subprocess.TimeoutExpired:
        deploying.kill()
        sys.exit("the Deploy did not end after the API could enter")
    print(f"the first Deploy {'ended in an error: pressed again' if ended else 'went on by itself'}", flush=True)
    # Docker waits up to a minute between two starts, with the container `unhealthy`, and a Deploy in that time ends at once.
    expect_later(lambda: terminal.run(AFTER, HAS_NO_PLACE, "{{.State.Health.Status}}").strip(), "healthy", "the API enters by itself",
                 seconds=300)
    # It is also what presses Deploy again.
    open_again(terminal, SimpleNamespace(ana=held.caio))
    held.expect_shut("after going back to before the column")
    held.lift("after going back to before the column")
    throw_away_the_database_of_before(terminal, AFTER, OPEN)


def restore_with_an_account_suspended(terminal, held, copy):
    print("\n=== Restore, with an account suspended since the copy", flush=True)
    expect(put_the_copy_in_place(terminal, copy)[-1], "CHECKED", "step 4 ended with `CHECKED`")
    expect(terminal.run(PLAIN, RESTORE, "> departures.sql").split(), ["CHECKED"], "nobody left an agency")
    terminal.run(PLAIN, RESTORE, "UPDATE auth.sessions")
    expect(terminal.run(PLAIN, REQUESTS, "DO $$ BEGIN").split(), ["DO"], "the requests to erase and the chat answered `DO`")
    expect(held.suspended(), "f", "the copy opens the account again")
    held.step("suspend")
    expect((held.suspended(), the_site_is_closed()), ("t", True), "the account is suspended before the site opens")
    open_again(terminal, SimpleNamespace(ana=held.caio))
    held.expect_shut("after the plain restore")
    held.lift("after the plain restore")
    throw_away_the_database_of_before(terminal, PLAIN, RESTORE)


def expect_later(read, wanted, what, seconds=120):
    """For what a Deploy does."""
    for _ in range(seconds):
        if read() == wanted:
            break
        time.sleep(1)
    expect(read(), wanted, what)


def throw_away_the_database_of_before(terminal, guide, title):
    terminal.folder = WORK
    terminal.run(guide, title, "rm -r /opt/imobflix-backup/restored")
    if guide == PLAIN:
        terminal.run(guide, title, "DROP DATABASE imobflix_before")
    else:
        terminal.run(guide, title, "DROP DATABASE <name>", name="imobflix_before")


def main():
    check_guides()
    if sys.argv[1:] == ["--check"]:
        print("every command of the guides was found")
        return
    [commit, scenes] = sys.argv[1:]
    prepare(["PROPERTIES_ENABLED", "DEVELOPMENTS_ENABLED", "DEVELOPMENT_UNITS_ENABLED", "RENTAL_MONTHS_ENABLED", "RENTAL_FEES_ENABLED",
             "TRANSFER_SHARES_ENABLED", "AGENCY_CREATION_ENABLED", "DEPARTURES_ENABLED", "AGENCY_PROPERTIES_ENABLED", "CONTRACT_TEMPLATES_ENABLED"])
    terminal = Terminal()
    deploy()
    if scenes == "account":
        return rehearse_the_account(terminal, commit)
    if scenes == "suspension":
        return rehearse_the_suspension(terminal, commit)
    account, agency = Account(), Agency()
    {"agency": rehearse_the_agency, "packages": rehearse_the_packages}[scenes](terminal, commit, account, agency)


def rehearse_the_agency(terminal, commit, account, agency):
    account.fill()
    dashboards = Dashboards(account, agency)
    offer = Offer(account, agency)
    turn_the_backup_on(terminal, commit)
    copy, copied_at = newest_copy()
    use_this_copy(copy)
    account.change()
    agency.change()
    dashboards.change()
    offer.hold(terminal, "held now")

    go_back_after_changes(terminal, account, agency, copy, offer)
    dashboards.expect_them(dashboards.of_now, "after going back")
    restore_the_copy(terminal, account, agency, copy, copied_at, offer)
    dashboards.expect_them(dashboards.of_the_copy, "after the plain restore")

    agency.ask(agency.bia, agency.taken)
    arrange(agency.bia, "Da Bia, depois da cópia")
    dashboards.of_bia = dashboards.of(agency.bia)
    agency.let_bia_leave()
    stop_a_restore_after_a_departure(terminal, agency, copy)
    refuse_a_version_without(terminal, account, agency, copy)
    go_back_after_a_departure(terminal, account, agency, copy)
    dashboards.expect_the_ones_of_who_left("after going back with Bia out")
    print("\nBoth guides brought back what they say. Rui did not come back, and neither did what left with Bia.")


def rehearse_the_packages(terminal, commit, account, agency):
    turn_the_backup_on(terminal, commit)
    delivery = Delivery(agency)
    restore_before_the_properties_are_copied(terminal, account, delivery)
    copy, outside = deliver_the_properties(terminal, delivery)
    go_back_before_the_arrival(terminal, account, delivery, copy, outside)
    print("\nBoth guides brought back what they say, before and after the properties of who left arrived.")


def rehearse_the_account(terminal, commit):
    closed = Closed()
    turn_the_backup_on(terminal, commit)
    copy, _ = newest_copy()
    use_this_copy(copy)
    closed.leave()
    go_back_after_changes_with_ana_erased(terminal, closed, copy)
    restore_with_ana_erased(terminal, closed, copy)
    print("\nBoth guides brought the data of Ana back, and `erase` took it out again. Nothing of Caio changed.")


def rehearse_the_suspension(terminal, commit):
    held = Suspended()
    # After the plain restore the API is stopped, and nobody would deliver what the copy still had waiting.
    held.wait_for_the_events()
    turn_the_backup_on(terminal, commit)
    copy, _ = newest_copy()
    use_this_copy(copy)
    held.step("suspend")
    held.expect_shut("after `suspend`")
    go_back_with_an_account_suspended(terminal, held, copy)
    held.step("suspend")
    go_back_to_before_the_column(terminal, held, copy)
    held.step("suspend")
    restore_with_an_account_suspended(terminal, held, copy)
    print("\nBoth guides kept the account of Ana suspended before the site opened, and lifting it gave everything back.")


if __name__ == "__main__":
    main()
