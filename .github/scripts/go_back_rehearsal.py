"""Goes back to the version before only by the Git ref, without a copy, on a machine that is thrown away:
go_back_rehearsal.py <folder of the version before> <folder of the new one> <every-day | question | other-amount>, as root. With
--check in the place of the scene it only says whether the two versions can do it, without Docker images and without root.

People use the new version by the API, also for what only it knows how to write. Then the version before is deployed over
the same database: it must start, read everything, change those same accounts, and leave no routine failing or writing
without end. At the end the new version is deployed again, and everything must still be there. All the data is invented.

`every-day`: for any two versions. A commission is confirmed, and the statement brings its money.
`question`: from PR 180 to PR 176. A commission confirmed after the question about an income of the same amount.
`other-amount`: from PR 182 to PR 181. A statement that settles two commissions, one of them with another amount, and a preview left open.

Limits: only between versions with the same migrations and the same volumes, which it checks: with others, going back needs the copy.
What only the new version writes needs a scene of its own: `every-day` does not know about it. The pages are not opened, only the API. It runs
as development, for the codes to go to Mailpit, and with the properties, the developments and the months of the rentals
on, which stay off on the air until they are allowed. The routines are only what runs when the API starts, and not what waits for an hour or a day.
The versions of deploy/ are used, but EasyPanel is not.
"""
import hashlib
import pathlib
import re
import subprocess
import sys
import time

import publish_rehearsal as publish
import restore_rehearsal as rehearsal
import volume_owners
from publish_rehearsal import SITE_FOLDER, columns, expect_same_rows, fill_ana, lost, read, rows_at_rest, use_version
from restore_rehearsal import Account, container, expect, expect_that, key, psql, shell

BEFORE, NEW = "imobflix-api:before", "imobflix-api:new"
FAILS = re.compile(r"ERROR|panicked|will (?:re)?try|will run again|gave up")
LATE = "2026-11-30"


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


def put_on_the_air(folder, image):
    """What changing the Git ref and pressing Deploy does."""
    use_version(folder, image)
    rehearsal.deploy(SITE_FOLDER)
    running = shell("docker", "inspect", "-f", "{{.Image}}", container("imobflix-api")).strip()
    expect(running, shell("docker", "image", "inspect", "-f", "{{.Id}}", image).strip(), f"the API on the air is {image}")
    code = shell("docker", "inspect", "-f", "{{.State.ExitCode}}", container("imobflix-migrate")).strip()
    expect(code, "0", f"the migration of {image} accepts the database")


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
    rehearsal.prepare(["PROPERTIES_ENABLED", "DEVELOPMENTS_ENABLED", "RENTAL_MONTHS_ENABLED"])
    print("\n=== The new version", flush=True)
    put_on_the_air(new, NEW)
    ran = migrations()
    ana, _, _ = fill_ana()
    owner = Account()
    owner.fill()
    books = {"every-day": EveryDay, "question": Question, "other-amount": OtherAmount}[scene](ana)
    books.write()
    work = Work(ana, owner)
    people = {"Ana": ana, "the owner of the rental": owner.ana}
    tables = columns()
    rows_at_rest(tables)
    expect_no_routine_fails("in the new version")
    pages, opened = {name: read(person) for name, person in people.items()}, work.opened()
    rows = rows_at_rest(tables)

    print("\n=== The version before, without a copy", flush=True)
    put_on_the_air(before, BEFORE)
    expect(migrations(), ran, "the two versions have the same migrations")
    expect_same_rows(rows, rows_at_rest(tables), "no row changed by itself", publish.ROUTINES)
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

    print("\n=== The new version again", flush=True)
    put_on_the_air(new, NEW)
    expect_same_rows(rows, rows_at_rest(tables), "no row changed by itself", publish.ROUTINES)
    go_on_signed_in(people)
    for name, person in people.items():
        publish.expect_same_pages(name, person, pages[name])
    expect(work.opened(), opened, "every file and every photo opens, the same")
    work.expect_done("in the new version again")
    books.write_again()
    rows_at_rest(tables)
    expect_no_routine_fails("in the new version again")
    expect_that(migrations() == ran, "no migration ran in the whole way")
    print("\nGoing back by the Git ref, and forward again, lost nothing of what was written.")


if __name__ == "__main__":
    main()
