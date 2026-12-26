"""Restores a copy made before a publication, and goes back to the version of the copy, on a machine that is thrown away:
restore_version_rehearsal.py <commit> <folder of the version on the air>, as root.

The version on the air is used and copied. This version is published over it, with its migrations, and used. Then the
two ways back of the guides run, each one with the version of before as the Git ref: `restore-after-changes.md`, and,
after this version is published once more, `backup.md`. The scenes are the ones of `agency` in restore_rehearsal.py, with
properties, developments, months of the rentals and agencies on, which is more than what is on the air.

Limits: the ones of `agency` in restore_rehearsal.py, but for the version, which changes here. EasyPanel is not used.
"""
import http.client
import json
import sys
import threading
import time
from contextlib import contextmanager

import restore_rehearsal as rehearsal
from publish_rehearsal import (ROUTINES, SITE_FOLDER, arrange_a_dashboard, buy_with_a_card, columns, deal, expect_same_rows, lose,
                               rows_at_rest, use_version, versions)
from restore_rehearsal import ROOT, Account, Agency, Terminal, container, expect, expect_that, key, psql, shell

BEFORE, NEW = "imobflix-api:published", "imobflix-api:e2e"
MIGRATIONS = 4
press_deploy = rehearsal.deploy


def deploy(folder=SITE_FOLDER):
    """Every Deploy of the scenes is of the version that was chosen last."""
    press_deploy(SITE_FOLDER)


def expect_on_the_air(image, had, what):
    running = shell("docker", "inspect", "-f", "{{.Image}}", container("imobflix-api")).strip()
    expect(running, shell("docker", "image", "inspect", "-f", "{{.Id}}", image).strip(), f"{what}, the API is {image}")
    code = shell("docker", "inspect", "-f", "{{.State.ExitCode}}", container("imobflix-migrate")).strip()
    expect((code, versions()), ("0", had), f"{what}, its migration accepted the database, which has {had} migrations")


def marks_of_the_emails():
    """Each row of the two tables that the e-mail of a request to erase marks, by table and id."""
    rows = {}
    for table in ("erasure_request_emails", "owner_notices"):
        for line in filter(None, psql(f"SELECT to_jsonb(t) FROM customers.{table} t").split("\n")):
            row = json.loads(line)
            rows[table, row["id"]] = row
    return rows


def finish_the_emails():
    """The API sends them when it starts and every 5 minutes. The one on the air sends its own before the rows are
    read, or the next one would, on starting, and the publication would seem to change them."""
    unsent = "SELECT count(*) FROM customers.erasure_request_emails WHERE sent_at IS NULL"
    before = marks_of_the_emails()
    expect_that(psql(unsent) != "0", "the e-mail of the request to erase still waits for the next round")
    shell("docker", "restart", container("imobflix-api"))
    for _ in range(60):
        if psql(unsent) == "0":
            break
        time.sleep(1)
    expect(psql(unsent), "0", "the version on the air sent it on starting, with no publication")
    after = marks_of_the_emails()
    expect(set(after), set(before), "and no row came or went")
    changed = {f"{key[0]}.{column}" for key, row in before.items() for column in row if row[column] != after[key][column]}
    expect(changed, {"erasure_request_emails.attempts", "erasure_request_emails.next_attempt_at", "erasure_request_emails.sent_at",
                     "owner_notices.emailed_on"}, "and only the marks of the sending changed")


@contextmanager
def measured(person):
    """For how long a page that reads the database did not answer. The page of the site itself is not in this machine."""
    answered, ended = [time.monotonic()], threading.Event()

    def ask():
        while not ended.wait(0.1):
            try:
                if person.call("GET", "/contacts")[0] == 200:
                    answered.append(time.monotonic())
            except (OSError, http.client.HTTPException, ValueError):
                pass

    asking = threading.Thread(target=ask, daemon=True)
    asking.start()
    yield
    time.sleep(2)
    ended.set()
    asking.join()
    expect_that(len(answered) > 10, "the page answered before or after the Deploy")
    gap = max(later - sooner for sooner, later in zip(answered, [*answered[1:], time.monotonic()]))
    print(f"MEASURED: the longest time without an answer in the Deploy was {gap:.1f} s", flush=True)


def publish_the_new_one(had, what, person):
    print(f"\n=== {what}", flush=True)
    # The guide says to wait for it after a copy.
    for _ in range(60):
        if shell("docker", "inspect", "-f", "{{.State.Health.Status}}", container("imobflix-rustfs")).strip() == "healthy":
            break
        time.sleep(1)
    use_version(ROOT, NEW)
    with measured(person):
        deploy()
    expect_on_the_air(NEW, had + MIGRATIONS, what)


def use_what_is_new(ana, wanted, card):
    """What the version of before has no place for."""
    ana.sign_in()
    ana.ok("POST", "/invitations", {"email": "ivo@example.com", "kind": "own_account"})
    [sent] = ana.ok("GET", "/invitations")
    expect((sent["email"], sent["kind"]), ("ivo@example.com", "own_account"), "Ana invites somebody only to create an account")
    expect(ana.ok("GET", "/dashboards"), [], "Ana has no dashboard yet")
    lose(ana, wanted)
    arrange_a_dashboard(ana, card, undated=0)
    day = psql(f"SELECT lost_on IS NOT NULL FROM customers.deals WHERE id = '{wanted}'")
    expect(day, "t", "the deal has the day it was lost")


def expect_nothing_new(ana, wanted, card, when):
    ana.sign_in()
    expect(ana.ok("GET", "/invitations"), [], f"{when}, that invitation is lost, as the guide says")
    role = "SELECT attnotnull FROM pg_attribute WHERE attrelid = 'auth.invitations'::regclass AND attname = 'role'"
    expect(psql(role), "t", f"{when}, every invitation needs a role again")
    expect(psql("SELECT to_regnamespace('dashboards') IS NULL"), "t", f"{when}, there is no place for a dashboard")
    found = ana.ok("GET", f"/deals/{wanted}")
    expect((found["id"], found["loss_reason"]), (wanted, None), f"{when}, the deal is open again, as in the copy")
    cards = ana.ok("GET", f"/finance/books/{card['book_id']}/cards")
    expect([(one["id"], one["invoice"]["pending"]) for one in cards], [(card["card_id"], 12_000)], f"{when}, the credit card is as in the copy")


def main():
    [commit, published] = sys.argv[1:]
    rehearsal.check_guides()
    rehearsal.prepare(["PROPERTIES_ENABLED", "DEVELOPMENTS_ENABLED", "RENTAL_MONTHS_ENABLED", "AGENCY_CREATION_ENABLED",
                       "DEPARTURES_ENABLED", "AGENCY_PROPERTIES_ENABLED"])
    rehearsal.deploy = deploy
    terminal = Terminal()
    use_version(published, BEFORE)
    deploy()
    had = versions()
    expect_on_the_air(BEFORE, had, "Before the publication")
    account, agency = Account(), Agency()
    account.fill()
    ana = account.ana
    wanted = deal(ana, account.lia, "Casa Inventada")
    book = ana.ok("POST", "/finance/books", {"action_id": key(), "name": "Empresa", "kind": "business"})["id"]
    [category] = [one["id"] for one in ana.ok("GET", f"/finance/books/{book}/catalog")["categories"] if one["name"] == "Marketing"]
    card = buy_with_a_card(ana, book, category)
    rehearsal.turn_the_backup_on(terminal, commit)
    copy, copied_at = rehearsal.newest_copy()
    rehearsal.use_this_copy(copy)

    finish_the_emails()
    ana.sign_in()
    tables = columns()
    rows = rows_at_rest(tables)
    publish_the_new_one(had, "The publication", ana)
    expect_same_rows(rows, rows_at_rest(tables), "the publication changed no row of before, with every area on", ROUTINES)
    account.expect_files("after the publication")
    use_what_is_new(ana, wanted, card)
    account.change()
    agency.change()

    # The Git ref of step 7. Nothing runs from it until the guide says to press Deploy.
    use_version(published, BEFORE)
    rehearsal.go_back_after_changes(terminal, account, agency, copy)
    expect_on_the_air(BEFORE, had, "After restore-after-changes.md")
    expect_nothing_new(ana, wanted, card, "after restore-after-changes.md")

    ana.sign_in()
    publish_the_new_one(had, "The publication, once more", ana)
    use_what_is_new(ana, wanted, card)
    use_version(published, BEFORE)
    rehearsal.restore_the_copy(terminal, account, agency, copy, copied_at)
    expect_on_the_air(BEFORE, had, "After backup.md")
    expect_nothing_new(ana, wanted, card, "after backup.md")
    print("\nBoth guides brought back what they say, on the version of before the publication.")


if __name__ == "__main__":
    main()
