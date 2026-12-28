"""The ways back of restore_rehearsal.py, with the copies of the backup service, on a machine that is thrown away:
restore_service_rehearsal.py <commit> agency|packages|account|suspension|machine|script, as root.

The first four are the scenes of restore_rehearsal.py, with every check they have. Only who makes the copy, and the
commands that take it out and put the files back, are others: "With a copy of the backup service", in the guide. The
service stops before each restore, no Deploy of it starts the service again, and it copies once more after the checks.
`machine`: the copy is opened on another machine, only with the key that reads: same rows, and each file with the same
content and type. Then files are lost, putting them back is interrupted and repeated, and what was sent later stays.
`script`: a copy of backup.sh, from before the role of the service, still comes back by its own commands, and the
service copies again after what the guide says.

NOT PROVED here: B2 itself, how EasyPanel treats a service that was stopped by hand, and a new server from nothing.
"""
import hashlib
import os
import re
import subprocess
import sys
import tarfile
import time
from types import SimpleNamespace

import backup_offsite_rehearsal as offsite
import backup_service_rehearsal as service
import publish_rehearsal as publish
import restore_rehearsal as rehearsal
from backup_service_rehearsal import KEYS, ROLE_PASSWORD, SERVICE, VALUES
from restore_rehearsal import (
    AFTER, BESIDE, ONE_FILE, PLAIN, RESTORE, REQUESTS, TEST_SERVICE, WITH_SERVICE, WORK, Terminal, bucket, container, expect,
    expect_that, pdf, picture, psql, shell,
)

by_the_script = {name: getattr(rehearsal, name) for name in ("prepare", "turn_the_backup_on", "newest_copy", "get_the_copy")}
WORDS = (f"copy{number}" for number in range(1, 100))


def state():
    return shell("docker", "inspect", "-f", "{{.State.Status}}", container(SERVICE)).strip()


def prepare(switches):
    by_the_script["prepare"](switches)
    rehearsal.turn("POSTGRES_BACKUP_PASSWORD", ROLE_PASSWORD)


def turn_the_backup_on(terminal, commit):
    service.start(site_is_up=True)
    service.copy_now(next(WORDS), COMPOSE_PROFILES="backup", **VALUES)


def newest_copy():
    newest = max(service.copies(), key=lambda copy: copy["time"])
    return newest["short_id"], newest["time"]


def stop_the_service(terminal):
    rehearsal.turn("COMPOSE_PROFILES", "")
    terminal.run(PLAIN, WITH_SERVICE, "docker stop <backup container>")
    expect(os.stat("/opt/imobflix-backup/service.env").st_mode & 0o777, 0o600, "only root reads what opens the copies")


def make_a_copy(missing=0):
    """After a restore, the guide first lets the service in the database again."""
    if state() != "running":
        Terminal().run(PLAIN, WITH_SERVICE, "roles.sh")
        expect(os.path.exists("/opt/imobflix-backup/service.env"), False, "what opens the copies left the disk")
    service.copy_now(next(WORDS), missing, COMPOSE_PROFILES="backup")


def get_the_copy(terminal, copy):
    stop_the_service(terminal)
    expect_that(copy in terminal.run(PLAIN, WITH_SERVICE, "restore.py copies"), "the list has the copy")
    answer = terminal.run(PLAIN, WITH_SERVICE, "restore.py get <id>", id=copy)
    expect_that("cópia inteira" in answer, "the copy came whole")


def get_beside(terminal, copy, folder):
    get_the_copy(terminal, copy)
    terminal.folder = folder
    terminal.run(AFTER, BESIDE, "cp /opt/imobflix-backup/restored/imobflix.dump")


def put_every_file_back(terminal):
    terminal.run(PLAIN, WITH_SERVICE, "docker start -a <rustfs key container>")
    expect(bucket(), set(), "the storage is new, and empty")
    terminal.run(PLAIN, WITH_SERVICE, "restore.py put")


def put_the_listed_back(terminal):
    terminal.run(PLAIN, ONE_FILE, "restore.py put files-to-put-back.txt")


def open_again(terminal, account):
    by_the_script["open_again"](terminal, account)
    expect(state(), "exited", "the service is still stopped: the Deploy did not start it")


by_the_script["open_again"] = rehearsal.open_again


# The scenes of its own

def files_of(path):
    """By name: content and type."""
    with tarfile.open(path) as tar:
        return {entry.name: (hashlib.sha256(tar.extractfile(entry).read()).hexdigest(), entry.pax_headers.get("SCHILY.xattr.user.mime_type"))
                for entry in tar}


def machine(terminal, commit):
    prepare([])
    rehearsal.deploy()
    ana = service.account()
    content = pdf("rg")
    customer = ana.customer("Lia Inventada")
    document = ana.upload(f"/contact-documents?kind=identity&contact_id={customer}", "rg.pdf", content)["id"]
    ana.ok("PUT", "/profile/photo", raw=picture(7), headers={"Content-Type": "application/octet-stream"})
    sent = service.fill_the_storage(1200, 60)
    tables = publish.columns()
    wanted = publish.rows_at_rest(tables)
    turn_the_backup_on(terminal, commit)
    [count] = re.findall(r"arquivos copiados: (\d+)", service.log())

    print("\n=== On another machine, with the key that only reads", flush=True)
    there = Terminal()
    there.folder = f"{WORK}/another-machine"
    os.mkdir(there.folder, 0o700)
    values = {"BACKUP_REPOSITORY": f"s3:{offsite.address(offsite.OFFSITE)}/{offsite.BUCKET}", "BACKUP_PASSWORD": VALUES["BACKUP_PASSWORD"],
              "BACKUP_KEY_ID": KEYS["reader"][0], "BACKUP_KEY_SECRET": KEYS["reader"][1]}
    with open(f"{there.folder}/service.env", "w", encoding="utf-8") as file:
        file.writelines(f"{name}={value}\n" for name, value in values.items())
    there.run(PLAIN, TEST_SERVICE, "restore.py copies", commit=commit)
    answer = there.run(PLAIN, TEST_SERVICE, "restore.py get latest")
    expect_that(f"banco e {count} arquivos" in answer, "it has as many files as the log of the service says")
    publish.expect_same_rows(wanted, publish.rows_of(tables, "restore-pg"), "every table has the same rows", publish.ROUTINES)
    first = files_of(f"{there.folder}/restored/files.tar")
    expect({name: first[name][0] for name in sent}, sent, "every invented file has the same content")
    [photo] = re.findall(r"^ *(\S+/profiles/\S+)$", answer, re.M)
    key = offsite.production_key()
    for name in (photo, "invented/small/7.txt", "invented/ação + 100% (1)?&=.pdf", "invented/twenty.bin"):
        head = offsite.s3(container("imobflix-rustfs"), key, "head-object", "--bucket", "imobflix-private", "--key", name)
        expect(first[name][1], head["ContentType"], f"{name} has the type that the storage gives")
    there.run(PLAIN, TEST_SERVICE, "tar xOf", photo=photo)
    with open(f"{there.folder}/photo", "rb") as file:
        expect(hashlib.sha256(file.read()).hexdigest(), first[photo][0], "the photo opens, the same")
    there.run(PLAIN, TEST_SERVICE, "docker rm -fv restore-pg")
    expect(os.listdir(there.folder), [], "nothing is left on the other machine")

    print("\n=== Files are lost, and putting them back is interrupted", flush=True)
    ana.sign_in()
    late = pdf("cnh")
    later = ana.upload(f"/contact-documents?kind=identity&contact_id={customer}", "cnh.pdf", late)["id"]
    whole = bucket()
    lost = {path for path in whole if "/invented/" in path}
    rehearsal.lose("/data/imobflix-private/invented")
    copy, _ = newest_copy()
    get_the_copy(terminal, copy)
    putting = terminal.start(PLAIN, WITH_SERVICE, "restore.py put")
    for _ in range(300):
        if running := shell("docker", "ps", "-q", "--filter", "ancestor=imobflix-restore").split():
            break
        time.sleep(0.1)
    # Slow, so that it is caught halfway.
    shell("docker", "update", "--cpus", "0.1", *running)
    for _ in range(120):
        if lost & bucket():
            break
        time.sleep(0.5)
    shell("docker", "kill", *running)
    expect_that(putting.wait(timeout=60), "it was interrupted")
    back = lost & bucket()
    expect_that(back and back != lost, f"halfway: {len(back)} of {len(lost)} are back")
    answer = terminal.run(PLAIN, WITH_SERVICE, "restore.py put")
    expect_that(f"arquivos de volta: {len(lost) - len(back)};" in answer, "repeated, it puts back only the ones that are missing")
    expect(bucket(), whole, "every file is there, with the one sent after the copy")
    make_a_copy()
    word = f"copy{len(service.copies())}"
    second = service.take_out(word)
    expect({name: second[name] for name in first}, first, "each one with the content and the type of before")
    ana.sign_in()
    for id, wanted_content in ((document, content), (later, late)):
        opened = rehearsal.digest(ana.ok("POST", f"/contact-documents/{id}/reveals")["url"])
        expect(opened, hashlib.sha256(wanted_content).hexdigest(), "the site opens the document, the same")


def script(terminal, commit):
    by_the_script["prepare"]([])
    rehearsal.deploy()
    ana = service.account()
    customer = ana.customer("Lia Inventada")
    # Nobody delivers what the copy still has waiting while the API is stopped.
    publish.rows_at_rest(publish.columns())
    by_the_script["turn_the_backup_on"](terminal, commit)
    copy, _ = by_the_script["newest_copy"]()
    rehearsal.use_this_copy(copy)

    print("\n=== The service comes later", flush=True)
    rehearsal.turn("POSTGRES_BACKUP_PASSWORD", ROLE_PASSWORD)
    rehearsal.deploy()
    shell("docker", "exec", container("imobflix-postgres"), "/docker-entrypoint-initdb.d/roles.sh")
    turn_the_backup_on(terminal, commit)
    ana.sign_in()
    lost = ana.customer("Rui Inventado")

    print("\n=== Restore the copy of the script", flush=True)
    stop_the_service(terminal)
    rehearsal.get_the_copy = by_the_script["get_the_copy"]
    expect(rehearsal.put_the_copy_in_place(terminal, copy)[-1], "CHECKED", "step 4 ended with `CHECKED`")
    expect(terminal.run(PLAIN, RESTORE, "> departures.sql").split(), ["CHECKED"], "nobody left an agency")
    terminal.run(PLAIN, RESTORE, "UPDATE auth.sessions")
    expect(terminal.run(PLAIN, REQUESTS, "DO $$ BEGIN").split(), ["DO"], "the requests to erase and the chat answered `DO`")
    open_again(terminal, SimpleNamespace(ana=ana))
    expect(ana.ok("GET", f"/contacts/{customer}")["name"], "Lia Inventada", "Ana reads what the copy has")
    expect(ana.call("GET", f"/contacts/{lost}")[0], 404, "and what came after it is lost, as the guide says")
    enters = "SELECT has_database_privilege('imobflix_backup', 'imobflix', 'CONNECT')"
    expect(psql(enters), "f", "the restored database does not let the service in")
    make_a_copy()
    expect(psql(enters), "t", "after what the guide says, it does, and it copied")


def main():
    [commit, scene] = sys.argv[1:]
    for name in ("prepare", "turn_the_backup_on", "newest_copy", "make_a_copy", "get_the_copy", "get_beside", "put_every_file_back",
                 "put_the_listed_back", "open_again"):
        setattr(rehearsal, name, globals()[name])
    if scene in ("machine", "script"):
        rehearsal.check_guides()
        {"machine": machine, "script": script}[scene](Terminal(), commit)
    else:
        rehearsal.main()
        # In `packages` a file is lost for good, and the copy has to say so.
        make_a_copy(missing=1 if scene == "packages" else 0)
    service.expect_no_secret()
    print(f"\nThe scene {scene} is over: all of it as expected.")


if __name__ == "__main__":
    main()
