"""Restores a copy made before a publication, and goes back to the version of the copy, on a machine that is thrown away:
restore_version_rehearsal.py <commit> <folder of the version on the air>, as root.

The version on the air is used and copied. This version is published over it, with its migrations, and used. Then the
two ways back of the guides run, each one with the version of before as the Git ref: `restore-after-changes.md`, and,
after this version is published once more, `backup.md`. The scenes are the ones of `agency` in restore_rehearsal.py, with
properties, developments, months of the rentals and agencies on, which is more than what is on the air.

Limits: the ones of `agency` in restore_rehearsal.py, but for the version, which changes here. EasyPanel is not used.
"""
import sys
import time

import restore_rehearsal as rehearsal
from publish_rehearsal import ROUTINES, SITE_FOLDER, columns, expect_same_rows, rows_at_rest, use_version, versions
from restore_rehearsal import ROOT, Account, Agency, Terminal, container, expect, shell

BEFORE, NEW = "imobflix-api:published", "imobflix-api:e2e"
MIGRATIONS = 3
press_deploy = rehearsal.deploy


def deploy(folder=SITE_FOLDER):
    """Every Deploy of the scenes is of the version that was chosen last."""
    press_deploy(SITE_FOLDER)


def expect_on_the_air(image, had, what):
    running = shell("docker", "inspect", "-f", "{{.Image}}", container("imobflix-api")).strip()
    expect(running, shell("docker", "image", "inspect", "-f", "{{.Id}}", image).strip(), f"{what}, the API is {image}")
    code = shell("docker", "inspect", "-f", "{{.State.ExitCode}}", container("imobflix-migrate")).strip()
    expect((code, versions()), ("0", had), f"{what}, its migration accepted the database, which has {had} migrations")


def publish_the_new_one(had, what):
    print(f"\n=== {what}", flush=True)
    # The guide says to wait for it after a copy.
    for _ in range(60):
        if shell("docker", "inspect", "-f", "{{.State.Health.Status}}", container("imobflix-rustfs")).strip() == "healthy":
            break
        time.sleep(1)
    use_version(ROOT, NEW)
    deploy()
    expect_on_the_air(NEW, had + MIGRATIONS, what)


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
    rehearsal.turn_the_backup_on(terminal, commit)
    copy, copied_at = rehearsal.newest_copy()
    rehearsal.use_this_copy(copy)

    tables = columns()
    rows = rows_at_rest(tables)
    publish_the_new_one(had, "The publication")
    expect_same_rows(rows, rows_at_rest(tables), "the publication changed no row of before, with every area on", ROUTINES)
    account.change()
    agency.change()

    # The Git ref of step 7. Nothing runs from it until the guide says to press Deploy.
    use_version(published, BEFORE)
    rehearsal.go_back_after_changes(terminal, account, agency, copy)
    expect_on_the_air(BEFORE, had, "After restore-after-changes.md")

    publish_the_new_one(had, "The publication, once more")
    use_version(published, BEFORE)
    rehearsal.restore_the_copy(terminal, account, agency, copy, copied_at)
    expect_on_the_air(BEFORE, had, "After backup.md")
    print("\nBoth guides brought back what they say, on the version of before the publication.")


if __name__ == "__main__":
    main()
