"""Goes back to the version before only by the Git ref, without a copy, on a machine that is thrown away:
go_back_rehearsal.py <folder of the version before> <folder of the new one> <every-day | site | question | other-amount>, as root. With
--check in the place of the scene it only says whether the two versions can do it, without Docker images and without root.

People use the new version by the API, also for what only it knows how to write. Then the version before is deployed over
the same database: it must start, read everything, change those same accounts, and leave no routine failing or writing
without end. At the end the new version is deployed again, and everything must still be there. All the data is invented.

`every-day`: for any two versions. A commission is confirmed, and the statement brings its money.
`site`: the same, with a dashboard, an agency and the e-mails. For two versions that have dashboards.
`question`: from PR 180 to PR 176. A commission confirmed after the question about an income of the same amount.
`other-amount`: from PR 182 to PR 181. A statement that settles two commissions, one of them with another amount, and a preview left open.

Limits: only between versions with the same migrations and the same volumes, which it checks: with others, going back needs the copy.
What only the new version writes needs a scene of its own: `every-day` does not know about it. Of the site, each page and its scripts must be
answered, but no browser runs them. Resend is of the rehearsal: it sends an id only once, as its documentation says. It runs
as development, for the codes of the phone to go to Mailpit, and with the properties, the developments and the months of the rentals
on, which stay off on the air until they are allowed. The routines are only what runs when the API starts, and not what waits for an hour or a day.
The versions of deploy/ are used, but EasyPanel is not.
"""
import collections
import hashlib
import json
import os
import pathlib
import re
import subprocess
import sys
import threading
import time
import uuid

import publish_rehearsal as publish
import restore_rehearsal as rehearsal
import start_from_zero_rehearsal as zero
import volume_owners
from publish_rehearsal import SITE_FOLDER, columns, expect_same_rows, fill_agency, fill_ana, lost, read, rows_at_rest, use_version
from restore_rehearsal import ROOT, SITE, Account, Person, container, expect, expect_that, form, key, psql, send, shell

BEFORE, NEW = "before", "new"
FAILS = re.compile(r"ERROR|panicked|will (?:re)?try|will run again|gave up")
LATE = "2026-11-30"
PAGES = ("/entrar", "/cadastro", "/termos", "/privacidade", "/", "/painel", "/clientes", "/negocios", "/agenda", "/financeiro",
         "/financeiro/lancamentos", "/financeiro/cartoes", "/imoveis", "/configuracoes/membros")
ASSET = re.compile(r"/_next/static/[\w./~%-]+\.(?:js|css)")
# What each kind of e-mail has as its id is written here. Between two versions that differ in it, one may arrive twice.
WRITES_THE_ID = {"terms": "backend/crates/auth/src/infra/database/postgres_terms_email_repository.rs",
                 "erasure": "backend/app/src/owner_notice_mailer.rs"}
SUBJECTS = {"terms": "Novos Termos a partir de", "erasure": "Conteste até"}
OPERATION = "operation@example.com"
OVERLAY = f"{ROOT}/.github/scripts/go_back_rehearsal.compose.yml"
SENT, ACCEPTED, ONE_AT_A_TIME = [], {}, threading.Lock()

compose_command = rehearsal.compose_command
rehearsal.compose_command = lambda *arguments, folder=ROOT: compose_command("-f", OVERLAY, *arguments, folder=folder)
mail_in_mailpit = rehearsal.mail_sent


class Resend(zero.Outside):
    """An id that it already accepted is not sent again, and with another text it is refused."""

    def do_POST(self):
        if self.path != "/emails":
            return super().do_POST()
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        with ONE_AT_A_TIME:
            id = self.headers["Idempotency-Key"]
            is_new = id not in ACCEPTED
            if ACCEPTED.setdefault(id, body) != body:
                return self.refuse()
            if is_new:
                SENT.append(body)
        self.answer({"id": str(uuid.uuid4())})

    def refuse(self):
        content = b'{"statusCode": 409, "name": "invalid_idempotent_request", "message": "invented"}'
        self.send_response(409)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(content)))
        self.end_headers()
        self.wfile.write(content)


def mail_sent(to, subject, pattern):
    """The codes of the phone stay in Mailpit."""
    if to.endswith("@whatsapp.localhost"):
        return mail_in_mailpit(to, subject, pattern)
    for _ in range(120):
        for message in reversed(SENT):
            if message["to"] == [to] and subject in message["subject"]:
                return re.search(pattern, message["text"])[0]
        time.sleep(0.5)
    sys.exit(f"no message arrived with the subject {subject}")


def sent_to_people():
    """The alerts of the operation depend on the machine, as the one of the disk."""
    return [f"{message['subject']} -> {message['to'][0]}" for message in SENT if message["to"] != [OPERATION]]


def check_versions(before, new):
    """Whether the version before accepts the database of the new one, and finds it."""
    def files(folder):
        found = {path.name: hashlib.sha256(path.read_bytes()).hexdigest() for path in pathlib.Path(folder).glob("backend/crates/*/migrations/*.sql")}
        expect_that(found, f"{folder} has migrations")
        return found

    old, now = files(before), files(new)
    if changed := sorted(name for name in old.keys() | now.keys() if old.get(name) != now.get(name)):
        sys.exit(f"not by the Git ref alone: going back between these two needs the copy. Other migrations:\n{chr(10).join(changed)}")
    if found := volume_owners.problems(new, before):
        sys.exit("\n".join(["not by the Git ref alone:", *found]))
    print(f"ok: the same {len(now)} migrations and the same volumes", flush=True)


def migrations():
    """The name and the hash of every one that ran, in every module."""
    tables = psql("SELECT format('%I.%I', schemaname, tablename) FROM pg_tables WHERE tablename LIKE '%sqlx%' ORDER BY 1").split()
    return {table: psql(f"SELECT version, encode(checksum, 'hex'), success FROM {table} ORDER BY 1") for table in tables}


def put_on_the_air(folder, version):
    """What changing the Git ref and pressing Deploy does."""
    use_version(folder, f"imobflix-api:{version}")
    os.environ["WEB_IMAGE"] = f"imobflix-web:{version}"
    rehearsal.deploy(SITE_FOLDER)
    for service in ("api", "web"):
        running = shell("docker", "inspect", "-f", "{{.Image}}", container(f"imobflix-{service}")).strip()
        image = shell("docker", "image", "inspect", "-f", "{{.Id}}", f"imobflix-{service}:{version}").strip()
        expect(running, image, f"on the air, imobflix-{service} is the one of the version {version}")
    code = shell("docker", "inspect", "-f", "{{.State.ExitCode}}", container("imobflix-migrate")).strip()
    expect(code, "0", f"the migration of the version {version} accepts the database")
    expect_the_site(version)


def expect_the_site(version):
    """As a browser asks for it, but nothing runs."""
    expect(send(f"{SITE}/api/health")[0], 200, "the API answers")
    assets = set()
    for page in PAGES:
        status, _, content = send(f"{SITE}{page}")
        content = content.decode()
        title = re.search(r"<title>([^<]+)", content)
        if status != 200 or not title or "não encontrada" in title[1]:
            sys.exit(f"NOT AS EXPECTED: {page} of the version {version}: {status} {title and title[1]}")
        assets |= set(ASSET.findall(content))
    expect_that(assets, f"the {len(PAGES)} pages are answered, with their titles")
    expect([asset for asset in sorted(assets) if send(f"{SITE}{asset}")[0] != 200], [], f"and so are their {len(assets)} scripts and styles")


def expect_no_routine_fails(when):
    """After the database is at rest: whatever writes without end never gets here."""
    waiting = "SELECT count(*) FROM kernel.outbox WHERE processed_at IS NULL"
    for _ in range(60):
        if psql(waiting) == "0":
            break
        time.sleep(1)
    expect(psql(f"{waiting} OR last_error IS NOT NULL"), "0", f"{when}, every event was delivered, and none failed on the way")
    api = container("imobflix-api")
    log = subprocess.run(["docker", "logs", api], text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=True).stdout
    expect([line for line in log.split("\n") if FAILS.search(line)], [], f"{when}, the log of the API has no error and nothing to try again")
    expect(shell("docker", "inspect", "-f", "{{.RestartCount}}", api).strip(), "0", f"{when}, the API never started again by itself")


class Books:
    """The company of Ana, with its commissions."""

    def __init__(self, ana):
        self.ana = ana
        [self.book] = [f"/finance/books/{book['id']}" for book in ana.ok("GET", "/finance/books") if book["name"] == "Empresa"]
        self.id = self.book.rsplit("/", 1)[1]
        catalog = ana.ok("GET", f"{self.book}/catalog")
        [self.income] = [one["id"] for one in catalog["categories"] if one["name"] == "Vendas diretas"]
        [self.account] = [one["id"] for one in catalog["accounts"] if one["name"] == "Conta Exemplo"]
        [self.lia] = [one["id"] for one in ana.ok("GET", "/contacts?per_page=100") if one["name"] == "Lia Inventada"]

    def receive(self, amount):
        return self.ana.ok("POST", f"{self.book}/entries", {
            "action_id": key(), "category": self.income, "date": LATE, "amount": amount, "description": "Pix inventado",
            "payment_method": "pix", "status": "settled", "frequency": "once", "account": self.account})[0]["id"]

    def close(self, fee):
        """A deal. The answer is its commission, still to be confirmed."""
        deal = publish.deal(self.ana, self.lia, f"Imóvel de {fee}")
        self.ana.ok("POST", f"/deals/{deal}/close", {
            "version": self.ana.ok("GET", f"/deals/{deal}")["version"], "property_title": f"Imóvel de {fee}",
            "sale_value_cents": 40_000_000, "fee": {"amount_cents": fee}, "closed_on": "2026-11-20"})
        for _ in range(30):
            found = [one["id"] for one in self.ana.ok("GET", "/finance/commissions?view=to_review") if one["deal"]["id"] == deal]
            if found:
                return found[0]
            time.sleep(1)
        sys.exit("the commission of the deal never came")

    def confirm(self, commission, amount, **more):
        return self.ana.call("POST", f"/finance/commissions/{commission}/confirmation", {
            "amount": amount, "book": self.id, "category": self.income, "date": LATE, "installments": 1, **more})

    def awaited(self, fee):
        """A confirmed commission. The answer is its only installment."""
        commission = self.close(fee)
        status, answer = self.confirm(commission, fee)
        expect(status, 200, f"a commission of {fee} is confirmed {answer if status != 200 else ''}".rstrip())
        [entry] = [one["id"] for one in self.entries() if one["origin_id"] == commission]
        return entry

    def entries(self):
        return self.ana.ok("GET", f"{self.book}/entries?year=2026&per_page=100")

    def entry(self, id):
        found = self.ana.ok("GET", f"{self.book}/entries/{id}")
        return found["status"], found["amount"], found["date"]

    def upload(self, name, *lines):
        """Each line is its code in the bank, its day and its amount."""
        content = "OFXHEADER:100\n<OFX>" + "".join(
            f"<STMTTRN><DTPOSTED>{day}<TRNAMT>{amount}<FITID>{code}<MEMO>Pix {code}</STMTTRN>" for code, day, amount in lines) + "</OFX>"
        return self.ana.upload(f"{self.book}/statement-imports?account={self.account}", name, content.encode())["import"]

    def import_lines(self, preview, *lines):
        return self.ana.call("POST", f"{self.book}/statement-imports/{preview['id']}/confirmation", {"lines": lines})


class EveryDay(Books):
    """What every version knows how to write."""

    def settle(self, amount, code, when):
        entry = self.awaited(amount)
        self.ana.ok("PUT", f"{self.book}/entries/{entry}", {**self.fields(entry), "status": "settled", "date": LATE, "account": self.account})
        expect(self.entry(entry), ("settled", amount, LATE), f"{when}, the money of a commission arrives")
        expect(self.situation(code), "new", f"{when}, a line that nobody imported is new")
        status, _ = self.import_lines(self.preview, {"number": 1, "situation": "new", "category": self.income})
        expect((status, self.situation(code)), (200, "already_imported"), f"{when}, it is imported once")

    def situation(self, code):
        number = code[1:]
        self.preview = self.upload(f"{code}.ofx", (code, f"20260{number}05", f"1{number}.34"))
        return self.preview["lines"][0]["situation"]

    def fields(self, id):
        found = self.ana.ok("GET", f"{self.book}/entries/{id}")
        return {**{name: found[name] for name in ("version", "description", "payment_method", "frequency", "note", "amount")},
                "category": found["category"]["id"], "subcategory": None, "card": None}

    def write(self):
        self.settle(510_000, "D1", "in the new version")

    def change_before(self):
        expect(self.situation("D1"), "already_imported", "the version before knows the line that the new one imported")
        self.settle(520_000, "D2", "in the version before")

    def write_again(self):
        expect([self.situation(code) for code in ("D1", "D2")], ["already_imported"] * 2, "the new version knows both")
        self.settle(530_000, "D3", "in the new version again")


class Site(EveryDay):
    """A dashboard, which each version changes."""

    CARDS = [{"id": "lost", "kind": "numbers", "title": "Perdidos", "width": 3, "height": 3, "chart": "number",
              "source": "lost_deals", "measures": ["count"], "period": "this_month"},
             {"id": "goal", "kind": "formula", "title": "Meta", "width": 3, "height": 3, "text": "={lost}*2", "format": "number"}]

    def lose(self, title):
        deal = publish.deal(self.ana, self.lia, title)
        self.ana.ok("POST", f"/deals/{deal}/lose", {"version": self.ana.ok("GET", f"/deals/{deal}")["version"], "reason": "price"})

    def expect_the_dashboard(self, name, lost_deals, when):
        [saved] = self.ana.ok("GET", "/dashboards")
        expect((saved["name"], saved["cards"]), (name, self.CARDS), f"{when}, the dashboard has its name, its cards and its formula")
        asked = {field: self.CARDS[0][field] for field in ("id", "source", "measures", "period")}
        [numbers] = self.ana.ok("POST", "/dashboard-numbers", {"cards": [asked]})
        expect((numbers["state"], numbers["columns"][0]["total"]), ("ok", lost_deals), f"{when}, and its number is right")
        return saved

    def rename(self, saved, name):
        self.ana.ok("PUT", f"/dashboards/{saved['id']}", {"version": saved["version"], "name": name, "cards": saved["cards"]})

    def write(self):
        super().write()
        self.lose("Loja Inventada")
        self.ana.ok("POST", "/dashboards", {"name": "Da versão nova", "cards": self.CARDS})
        self.expect_the_dashboard("Da versão nova", 1, "in the new version")
        self.ana.pages.append("/dashboards")

    def change_before(self):
        super().change_before()
        self.rename(self.expect_the_dashboard("Da versão nova", 1, "in the version before"), "Da anterior")
        self.lose("Chácara Inventada")
        self.expect_the_dashboard("Da anterior", 2, "after it was changed there")

    def write_again(self):
        super().write_again()
        self.rename(self.expect_the_dashboard("Da anterior", 2, "in the new version again"), "Da nova outra vez")
        self.expect_the_dashboard("Da nova outra vez", 2, "after it was changed there")


class Question(Books):
    """What only the new version asks: is this income the commission?"""

    def expect_question(self, amount, when):
        income, commission = self.receive(amount), self.close(amount)
        status, answer = self.confirm(commission, amount)
        expect((status, answer["error"]["code"], answer["error"]["similar_income"]["id"]), (409, "similar_income", income),
               f"{when}, an income of the same amount is asked about")
        status, _ = self.confirm(commission, amount, similar_income_id=income)
        expect(status, 200, f"{when}, the commission is confirmed after the answer")

    def write(self):
        self.expect_question(500_000, "in the new version")

    def change_before(self):
        self.receive(600_000)
        status, _ = self.confirm(self.close(600_000), 600_000)
        expect(status, 200, "KNOWN LOSS: the version before confirms it without the question")

    def write_again(self):
        self.expect_question(700_000, "in the new version again")


class OtherAmount(Books):
    """What only the new version writes: an installment settled with the amount of the line."""

    FILE = ("extrato.ofx", ("L1", "20261210", "5000.00"), ("L2", "20261210", "5700.00"))

    def situations(self):
        return [line["situation"] for line in self.upload(*self.FILE)["lines"]]

    def write(self):
        self.same, self.other, self.last = self.awaited(500_000), self.awaited(600_000), self.awaited(700_000)
        self.preview = self.upload(*self.FILE)
        first, second = self.preview["lines"]
        expect((first["situation"], first["similar"]["id"], second["situation"]), ("similar", self.same, "new"),
               "the statement suggests only the commission of the same amount")
        self.lines = [
            {"number": 1, "situation": "similar", "settles_entry_id": self.same},
            {"number": 2, "situation": "new", "settles_with_other_amount": {"entry_id": self.other, "expected_amount": 600_000}}]
        status, answer = self.import_lines(self.preview, *self.lines)
        expect(status, 200, f"the statement settles the two {answer if status != 200 else ''}".rstrip())
        expect(len(answer["data"]["other_amounts"]), 1, "one of them with another amount")
        self.answer = {name: value for name, value in answer["data"].items() if name != "other_amounts"}
        expect(self.answer, {"entries": 0, "settled_entries": 2, "newest_on": "2026-12-10"}, "and no entry is created")
        self.expect_settled("in the new version")
        # The page of the new version that stays open while the version before comes back.
        self.open = self.upload("outro.ofx", ("L3", "20261211", "6600.00"))
        self.open_line = {"number": 1, "situation": "new", "settles_with_other_amount": {"entry_id": self.last, "expected_amount": 700_000}}

    def expect_settled(self, when):
        expect([self.entry(id) for id in (self.same, self.other)],
               [("settled", 500_000, "2026-12-10"), ("settled", 570_000, "2026-12-10")], f"{when}, the two have the money that came")

    def change_before(self):
        self.expect_settled("in the version before")
        expect(self.situations(), ["already_imported"] * 2, "the version before knows the two lines")
        status, answer = self.import_lines(self.preview, *self.lines)
        expect((status, answer["data"]), (200, self.answer), "the same confirmation again gives the same numbers, without other_amounts")
        had = self.entries()
        status, answer = self.import_lines(self.open, self.open_line)
        expect((status, answer["error"].get("field")), (422, "lines[0].category"), "the page that stayed open is refused")
        expect(self.entries(), had, "and nothing of it is saved")
        found = self.ana.ok("GET", f"{self.book}/entries/{self.other}")
        fields = {name: found[name] for name in ("version", "description", "payment_method", "frequency", "note")}
        self.ana.ok("PUT", f"{self.book}/entries/{self.other}", {
            **fields, "category": found["category"]["id"], "subcategory": None, "account": None, "card": None,
            "amount": 600_000, "date": "2026-12-20", "status": "pending"})
        expect(self.entry(self.other), ("pending", 600_000, "2026-12-20"), "the version before undoes the one with another amount")

    def write_again(self):
        expect(self.entry(self.other), ("pending", 600_000, "2026-12-20"), "what was undone in the version before stays undone")
        expect(self.situations(), ["already_imported", "new"], "only the line that was not undone is known")
        status, answer = self.import_lines(self.open, self.open_line)
        expect((status, answer.get("data", {}).get("settled_entries")), (200, 1), "the page that stayed open now settles its commission")
        expect(self.entry(self.last), ("settled", 660_000, "2026-12-11"), "with the amount of its line")


class Work:
    """What people do every day, in the two accounts."""

    def __init__(self, ana, owner):
        self.ana, self.owner = ana, owner
        [self.deal] = [one["id"] for one in ana.ok("GET", "/deals?per_page=100") if one["property_title"] == "Apartamento Inventado"]
        [self.rui] = [one["id"] for one in ana.ok("GET", "/contacts?per_page=100") if one["name"] == "Rui Inventado"]
        ana.pages += [f"/follow-ups?deal_id={self.deal}"]
        owner.ana.pages = [
            "/me", owner.house, f"{owner.house}/rentals", "/contacts?per_page=100", f"/contacts/{owner.lia}",
            *(f"{owner.rental}/months/2026-0{month}" for month in (1, 2))]

    def opened(self):
        """The files and the photos, by their content."""
        files = {name: self.owner.opened(path) for name, path in self.owner.files.items()}
        return files, {name: self.owner.photos(album) for name, album in self.owner.albums.items()}

    def follow_ups(self):
        return self.ana.ok("GET", f"/follow-ups?deal_id={self.deal}")

    def go_on(self):
        ana = self.ana
        [first] = self.follow_ups()
        ana.ok("POST", f"/follow-ups/{first['id']}/complete", {"kind": "note", "text": "Feito inventado"})
        ana.ok("POST", "/follow-ups", {"action": "Mandar a proposta", "due_on": "2027-07-01", "contact_id": self.rui, "deal_id": self.deal,
                                        "assignee_id": first["assignee"]["id"], "action_id": key()})
        [stage] = [one["id"] for one in ana.ok("GET", "/stages") if one["name"] == "Proposta"]
        ana.ok("POST", f"/deals/{self.deal}/place", {"version": ana.ok("GET", f"/deals/{self.deal}")["version"], "stage_id": stage, "place": "first"})
        ana.customer("Nina Inventada")
        self.owner.pay("2026-02", "receipt", 100_000)
        self.expect_done("in the version before")

    def expect_done(self, when):
        expect([one["action"] for one in self.follow_ups()], ["Mandar a proposta"], f"{when}, one follow-up is done and another waits")
        self.owner.expect_months([(0, 225_000), (150_000, 90_000)], f"{when}, after the payment of February")


class Mail:
    """The e-mails that are tried for more than a day, when Resend accepts one and its answer is lost."""

    MARKS = {"terms": "auth.terms_emails", "erasure": "customers.erasure_request_emails"}

    def __init__(self, folders):
        self.dora, self.caio = fill_agency()
        files = {kind: [pathlib.Path(folder, file).read_bytes() for folder in folders] for kind, file in WRITES_THE_ID.items()}
        self.again = {kind: int(before != new) for kind, (before, new) in files.items()}
        self.wanted = collections.Counter()

    def ask_to_erase(self, name):
        """A customer of Caio. The e-mail goes to Caio."""
        contact = self.caio.customer(name, ownership="me")
        sent = form(("reason", "A pessoa pediu"), ("current_password", self.dora.password))
        self.dora.ok("POST", f"/contacts/{contact}/erasure-requests", **sent)

    def deploy(self):
        shell("docker", "stop", container("imobflix-api"))
        rehearsal.deploy(SITE_FOLDER)

    def expect_all_sent(self):
        for table in self.MARKS.values():
            for _ in range(120):
                if psql(f"SELECT count(*) FROM {table} WHERE sent_at IS NULL") == "0":
                    break
                time.sleep(1)
            expect(psql(f"SELECT count(*) FROM {table} WHERE sent_at IS NULL"), "0", f"no e-mail waits in {table}")

    def found(self):
        return collections.Counter({kind: sum(subject in message["subject"] for message in SENT) for kind, subject in SUBJECTS.items()})

    def send_the_new_ones(self, terms, erasure, when):
        """The routine of the requests waits 5 minutes, but for when the API starts."""
        for _ in range(90):
            if psql("SELECT count(*) FROM auth.terms_emails") == psql("SELECT count(*) FROM auth.users"):
                break
            time.sleep(1)
        self.deploy()
        self.expect_all_sent()
        self.wanted.update(terms=terms, erasure=erasure)
        expect(self.found(), self.wanted, f"{when}, each e-mail arrived once")

    def lose_the_answers(self, deploy, terms, erasure, when):
        """Every e-mail is as if Resend had not answered. `terms` and `erasure` are how many the version of now has never sent."""
        shell("docker", "stop", container("imobflix-api"))
        for table in self.MARKS.values():
            psql(f"UPDATE {table} SET sent_at = NULL, next_attempt_at = now() - interval '1 minute'")
        deploy()
        self.expect_all_sent()
        self.wanted.update(terms=terms * self.again["terms"], erasure=erasure * self.again["erasure"])
        expect(self.found(), self.wanted, f"{when}, {sum(self.wanted.values())} e-mails arrived in all")

    def rehearse(self, before, new):
        """The answers are lost at the worst moment: right before each Deploy."""
        print(f"\n=== The answers of Resend are lost. The id of an e-mail changes between the two versions: {self.again}", flush=True)
        self.lose_the_answers(lambda: put_on_the_air(before, BEFORE), 4, 1, "after going back")
        self.lose_the_answers(self.deploy, 0, 0, "lost once more in the version before, nothing arrives again:")
        Person().sign_up("Eva")
        self.dora.sign_in()
        self.caio.sign_in()
        self.ask_to_erase("Nilo Inventado")
        self.send_the_new_ones(1, 1, "with two more in the version before")
        self.lose_the_answers(lambda: put_on_the_air(new, NEW), 1, 1, "after the new version is published")
        self.lose_the_answers(self.deploy, 0, 0, "lost once more in the new version, nothing arrives again:")
        expect_no_routine_fails("after the answers were lost")


def go_on_signed_in(people):
    for name, person in people.items():
        expect(person.call("POST", "/sessions/refresh")[0], 204, f"the session of {name} goes on after the Deploy")


def expect_older_reads(people, new):
    """The version before may have fewer fields, and each one that it has must be the same."""
    for name, person in people.items():
        now = read(person)
        expect([found for page in person.pages if (found := lost(now[page], new[name][page], page))], [], f"{name} reads the same {len(person.pages)} pages")


def main():
    before, new, scene = sys.argv[1:]
    check_versions(before, new)
    if scene == "--check":
        return
    rehearsal.prepare(["PROPERTIES_ENABLED", "DEVELOPMENTS_ENABLED", "RENTAL_MONTHS_ENABLED", "AGENCY_CREATION_ENABLED"])
    if scene == "site":
        # Far away: it is announced to everybody, and asks for nothing.
        rehearsal.turn("TERMS_VERSIONS", "1.0@2999-01-15")
    rehearsal.mail_sent, zero.Outside = mail_sent, Resend
    zero.start_the_outside()
    print("\n=== The new version", flush=True)
    put_on_the_air(new, NEW)
    ran = migrations()
    ana, _, _ = fill_ana()
    owner = Account()
    owner.fill()
    books = {"every-day": EveryDay, "site": Site, "question": Question, "other-amount": OtherAmount}[scene](ana)
    books.write()
    work = Work(ana, owner)
    people = {"Ana": ana, "the owner of the rental": owner.ana}
    if scene == "site":
        mail = Mail((before, new))
        people |= {"Dora": mail.dora, "Caio": mail.caio}
        mail.ask_to_erase("Zeca Inventado")
        mail.send_the_new_ones(4, 1, "in the new version")
    tables = columns()
    rows_at_rest(tables)
    expect_no_routine_fails("in the new version")
    pages, opened = {name: read(person) for name, person in people.items()}, work.opened()
    rows, told = rows_at_rest(tables), sent_to_people()

    print("\n=== The version before, without a copy", flush=True)
    put_on_the_air(before, BEFORE)
    expect(migrations(), ran, "the two versions have the same migrations")
    expect_same_rows(rows, rows_at_rest(tables), "no row changed by itself", publish.ROUTINES)
    expect(sent_to_people(), told, f"and none of the {len(told)} e-mails that were sent goes out again")
    expect_no_routine_fails("in the version before")
    go_on_signed_in(people)
    expect_older_reads(people, pages)
    expect(work.opened(), opened, "every file and every photo opens, the same")
    for person in people.values():
        person.sign_in()
    print("ok: the two sign in again", flush=True)
    books.change_before()
    work.go_on()
    rows_at_rest(tables)
    expect_no_routine_fails("after people used the version before")
    pages, rows = {name: read(person) for name, person in people.items()}, rows_at_rest(tables)
    told = sent_to_people()

    print("\n=== The new version again", flush=True)
    put_on_the_air(new, NEW)
    expect_same_rows(rows, rows_at_rest(tables), "no row changed by itself", publish.ROUTINES)
    expect(sent_to_people(), told, f"and none of the {len(told)} e-mails that were sent goes out again")
    go_on_signed_in(people)
    for name, person in people.items():
        publish.expect_same_pages(name, person, pages[name])
    expect(work.opened(), opened, "every file and every photo opens, the same")
    work.expect_done("in the new version again")
    books.write_again()
    rows_at_rest(tables)
    expect_no_routine_fails("in the new version again")
    if scene == "site":
        mail.rehearse(before, new)
        ana.sign_in()
        books.expect_the_dashboard("Da nova outra vez", 2, "after going back and forward once more")
    expect_that(migrations() == ran, "no migration ran in the whole way")
    print("\nGoing back by the Git ref, and forward again, lost nothing of what was written.")


if __name__ == "__main__":
    main()
