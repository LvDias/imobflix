"""Sends the backup to a storage apart, with one key that writes and one that only reads, on a machine that is thrown away:
backup_offsite_rehearsal.py <commit> keys|away, as root. Each one starts from nothing, so they run at the same time.
`--check` only looks for the commands of the guide, without running any. All the data is invented, and nothing leaves
the machine: the e-mail of the operation is written to a file in the place of curl. It needs the `aws` command there.

`keys`: the copy goes up and comes back the same with the key that only reads. The key of the server hides, and
neither erases for good nor changes what is there: the key of the account brings back what was hidden. With `KEEP_DAYS`,
the backup takes out the copy that is too old, and only that one.
`away`: the storage is off. The backup ends with an error, sends the e-mail and lets the files go on while it insists.

The storage is another RustFS, with versions on and the permissions that the guide asks for in B2: deleting only hides.

Limits: it says nothing of B2 itself, neither of its keys, of its 14 days, of HTTPS nor of its limits. The database has
one invented table, and not the ones of the API, which restore_rehearsal.py restores. A storage that takes the connection
and never answers is not tried.
"""
import hashlib
import json
import os
import re
import secrets
import shutil
import subprocess
import sys
import time

import restore_rehearsal as rehearsal
from restore_rehearsal import (
    BACKUPS, ON, PLAIN, ROOT, TEST, WORK, Terminal, command_of, container, expect, expect_that, psql, shell,
)

OFFSITE, BUCKET = "offsite", "imobflix-backup"
EMAILS = f"{WORK}/emails"
RESTORE = "./backup.sh restore latest --no-lock"
FORGET = "./backup.sh forget latest --prune --max-unused 0"
USED = [(ON, "curl -fsSL -o backup.sh"), (ON, "RESTIC_REPOSITORY="), (ON, "./backup.sh init"), (TEST, RESTORE)]
PROVE = "Prove the key (once, with Luan)"

# What the guide gives to each key in B2, in the words of S3. `DeleteObject` alone hides; `DeleteObjectVersion` is nobody's.
READS = ["s3:ListBucket", "s3:GetBucketLocation", "s3:GetObject"]
POLICIES = {"server": [*READS, "s3:PutObject", "s3:DeleteObject"], "reader": READS}
KEYS = {who: (secrets.token_hex(8), secrets.token_hex(16)) for who in ("account", *POLICIES)}


def check_guide():
    for title, part in USED:
        command_of(PLAIN, title, part)
    if FORGET not in command_of(PLAIN, PROVE, "./backup.sh check"):
        sys.exit(f"{PLAIN}, {PROVE}: no {FORGET}")


def address(name):
    found = shell("docker", "inspect", "-f", "{{range .NetworkSettings.Networks}}{{.IPAddress}} {{end}}", name)
    return f"http://{found.split()[0]}:9000"


def s3(name, key, command, *arguments, refused=False):
    done = subprocess.run(
        ["aws", "--endpoint-url", address(name), "s3api", command, *arguments], capture_output=True, text=True,
        env={**os.environ, "AWS_ACCESS_KEY_ID": key[0], "AWS_SECRET_ACCESS_KEY": key[1], "AWS_DEFAULT_REGION": "us-east-1",
             "AWS_REQUEST_CHECKSUM_CALCULATION": "when_required", "AWS_RESPONSE_CHECKSUM_VALIDATION": "when_required"})
    if refused:
        if not done.returncode or "AccessDenied" not in done.stderr:
            sys.exit(f"NOT AS EXPECTED: refused: {refused}\n  ended with {done.returncode}: {done.stderr}")
        return print(f"ok: refused: {refused}", flush=True)
    if done.returncode:
        sys.exit(f"{command}: {done.stderr}")
    return json.loads(done.stdout) if done.stdout.strip() else {}


def start_storage(name, key):
    """Over what its volume already has."""
    with open(f"{ROOT}/deploy/compose.prod.yml", encoding="utf-8") as file:
        image = re.search(r"image: (rustfs/rustfs:\S+)", file.read())[1]
    shell("docker", "run", "-d", "--name", name, "-e", f"RUSTFS_ACCESS_KEY={key[0]}", "-e", f"RUSTFS_SECRET_KEY={key[1]}",
          "-v", f"{name}-data:/data", "-v", f"{WORK}/policies:/policies:ro", image)
    wait_for(name)


def wait_for(name):
    shell("docker", "exec", name, "timeout", "60", "sh", "-c",
          "until curl -fsS http://localhost:9000/health/ready; do sleep 1; done")


def wait_for_the_bucket():
    """The storage of the site creates it by itself, and may say that it is ready before that."""
    for _ in range(60):
        try:
            return rehearsal.in_storage(container("imobflix-rustfs"), "object", "list", "r/imobflix-private/")
        except subprocess.CalledProcessError:
            time.sleep(1)
    sys.exit("the bucket imobflix-private was not created")


def make_the_storage_apart():
    os.makedirs(f"{WORK}/policies")
    for who, actions in POLICIES.items():
        with open(f"{WORK}/policies/{who}.json", "w", encoding="utf-8") as file:
            json.dump({"Version": "2012-10-17", "Statement": [
                {"Effect": "Allow", "Action": actions, "Resource": [f"arn:aws:s3:::{BUCKET}", f"arn:aws:s3:::{BUCKET}/*"]}]}, file)
    start_storage(OFFSITE, KEYS["account"])
    account = OFFSITE, KEYS["account"]
    s3(*account, "create-bucket", "--bucket", BUCKET)
    s3(*account, "put-bucket-versioning", "--bucket", BUCKET, "--versioning-configuration", "Status=Enabled")
    for who in POLICIES:
        rehearsal.in_storage(OFFSITE, "admin", "policy", "create", "r", who, f"/policies/{who}.json")
        rehearsal.in_storage(OFFSITE, "admin", "user", "add", "r", *KEYS[who])
        rehearsal.in_storage(OFFSITE, "admin", "policy", "attach", "r", who, "--user", KEYS[who][0])


def write_env(folder, who, password, lines=None, days=""):
    values = {
        "RESTIC_REPOSITORY": f"s3:{address(OFFSITE)}/{BUCKET}", "RESTIC_PASSWORD": password,
        "AWS_ACCESS_KEY_ID": KEYS[who][0], "AWS_SECRET_ACCESS_KEY": KEYS[who][1], "KEEP_DAYS": days,
        "RESEND_API_KEY": "invented", "EMAIL_FROM": "backup@example.com", "ALERT_EMAIL": "operation@example.com",
    }
    names = [line.split("=")[0] for line in command_of(PLAIN, ON, "RESTIC_REPOSITORY=").split("\n")]
    expect(names, list(values), "backup.env has the lines that the guide shows")
    with open(f"{folder}/backup.env", "w", encoding="utf-8") as file:
        file.writelines(f"{name}={values[name]}\n" for name in names[:lines])
    os.chmod(f"{folder}/backup.env", 0o600)


def production_key():
    with open(f"{WORK}/panel.env", encoding="utf-8") as file:
        values = dict(line.strip().split("=", 1) for line in file)
    return values["RUSTFS_ACCESS_KEY"], values["RUSTFS_SECRET_KEY"]


def add_data(name):
    """More rows and a new file, so that no two copies are the same."""
    psql("CREATE TABLE IF NOT EXISTS invented (id serial PRIMARY KEY, name text, noise text);"
         f"INSERT INTO invented (name, noise) "
         f"SELECT 'Inventação {name} ' || n, md5(random()::text) FROM generate_series(1, 5000) n")
    with open(f"{WORK}/{name}", "wb") as file:
        file.write(os.urandom(3_000_000))
    s3(container("imobflix-rustfs"), production_key(), "put-object", "--bucket", "imobflix-private",
       "--key", f"invented/{name}.pdf", "--body", f"{WORK}/{name}")


def data(storage, database="imobflix"):
    """The rows, and each file as the storage gives it."""
    files, at = {}, (storage, production_key())
    for file in s3(*at, "list-objects-v2", "--bucket", "imobflix-private")["Contents"]:
        s3(*at, "get-object", "--bucket", "imobflix-private", "--key", file["Key"], f"{WORK}/file")
        with open(f"{WORK}/file", "rb") as content:
            files[file["Key"]] = hashlib.sha256(content.read()).hexdigest()
    return psql("SELECT count(*), md5(string_agg(t::text, '|' ORDER BY id)) FROM invented t", database), files


def restic_is_running():
    images = [subprocess.run(["docker", "inspect", "-f", "{{.Config.Image}}", id], capture_output=True, text=True).stdout
              for id in shell("docker", "ps", "-q").split()]
    return any(image.startswith("restic/restic") for image in images)


def back_up():
    """As the cron does. The answer is the code it ends with, what it said and, every 5 seconds while restic runs, how
    the storage of the site was."""
    states = []
    with open(f"{WORK}/backup.log", "w+", encoding="utf-8") as log:
        running = subprocess.Popen([f"{BACKUPS}/backup.sh"], stdout=log, stderr=subprocess.STDOUT)
        while running.poll() is None:
            if restic_is_running():
                states.append(shell("docker", "inspect", "-f", "{{.State.Status}}", container("imobflix-rustfs")).strip())
            time.sleep(5)
        log.seek(0)
        said = log.read()
    print(said[-6000:], flush=True)
    expect("backup finished" in said, running.returncode == 0, "`backup finished` only comes with a good end")
    return running.returncode, said, states


def snapshots():
    return {one["id"] for one in json.loads(shell(f"{BACKUPS}/backup.sh", "snapshots", "--json"))}


def copies():
    return len(snapshots())


def restored(number, password):
    """On another machine, with the key that only reads and the first four lines, as "Test a backup" says."""
    folder, name = f"{WORK}/reader-{number}", f"restored{number}"
    os.makedirs(folder, 0o700)
    shutil.copy(f"{BACKUPS}/backup.sh", folder)
    write_env(folder, "reader", password, 4)
    terminal = Terminal()
    terminal.folder = folder
    terminal.run(PLAIN, TEST, RESTORE)
    psql(f"CREATE DATABASE {name}")
    with open(f"{terminal.folder}/imobflix.dump", "rb") as dump:
        subprocess.run(["docker", "exec", "-i", container("imobflix-postgres"), "pg_restore", "-U", "imobflix", "-d", name,
                        "--exit-on-error"], stdin=dump, check=True)
    with open(f"{terminal.folder}/rustfs.tar", "rb") as files:
        subprocess.run(["docker", "run", "--rm", "-i", "-v", f"{name}-data:/data", "postgres:18.7", "tar", "x", "-C", "/data"],
                       stdin=files, check=True)
    start_storage(name, production_key())
    return data(name, name)


def versions():
    """What is in the storage apart, hidden or not: for each version, its content; and the marks that hide."""
    listed = s3(OFFSITE, KEYS["account"], "list-object-versions", "--bucket", BUCKET)
    kept = {(one["Key"], one["VersionId"]): (one["ETag"], one["Size"]) for one in listed.get("Versions", [])}
    return kept, {(one["Key"], one["VersionId"]) for one in listed.get("DeleteMarkers", [])}


def delete(who, objects):
    """Many at once, as `b2 rm --recursive` does. The answer is how many it refused."""
    objects = [{"Key": key, **({"VersionId": version} if version else {})} for key, version in objects]
    expect_that(0 < len(objects) <= 1000, f"{len(objects)} to delete with the key of the {who}")
    with open(f"{WORK}/delete.json", "w", encoding="utf-8") as file:
        json.dump({"Objects": objects, "Quiet": True}, file)
    errors = s3(OFFSITE, KEYS[who], "delete-objects", "--bucket", BUCKET, "--delete", f"file://{WORK}/delete.json").get("Errors", [])
    expect({error["Code"] for error in errors} - {"AccessDenied"}, set(), "nothing fails for another reason")
    return len(errors)


def expect_all_there(before, what):
    now, _ = versions()
    expect({one: now.get(one) for one in before[0]}, before[0], what)


def undo(before):
    """The key of the account takes away what came after, the marks included, and what was hidden is there again."""
    kept, marks = versions()
    delete("account", (set(kept) | marks) - set(before[0]) - before[1])
    expect(versions(), before, "the storage is as it was")


def rehearse_the_keys(password):
    first = data(container("imobflix-rustfs"))
    add_data("second")
    second = data(container("imobflix-rustfs"))
    expect_that(first != second, "the two copies are not the same")
    expect(back_up()[0], 0, "the second copy went up")
    expect(copies(), 2, "both copies are in the storage apart")
    expect(restored(1, password), second, "the rows and the files come back the same, with the key that only reads")

    before = versions()
    [key, version] = next(one for one in before[0] if one[0].startswith("data/"))
    with open(f"{WORK}/ruined", "wb") as file:
        file.write(b"ruined")
    at = "--bucket", BUCKET, "--key", key
    s3(OFFSITE, KEYS["reader"], "put-object", *at, "--body", f"{WORK}/ruined", refused="the key that reads does not write")
    s3(OFFSITE, KEYS["reader"], "delete-object", *at, refused="nor hides")
    s3(OFFSITE, KEYS["reader"], "delete-object", *at, "--version-id", version, refused="nor erases")
    s3(OFFSITE, KEYS["server"], "delete-object", *at, "--version-id", version, refused="the key of the server does not erase")
    expect(delete("server", before[0]), len(before[0]), "nor many at once: every one is refused")
    s3(OFFSITE, KEYS["server"], "put-bucket-versioning", "--bucket", BUCKET, "--versioning-configuration", "Status=Suspended",
       refused="nor stops keeping the versions")
    rule = {"ID": "now", "Status": "Enabled", "Filter": {"Prefix": ""}, "NoncurrentVersionExpiration": {"NoncurrentDays": 1}}
    shorter = "put-bucket-lifecycle-configuration", "--bucket", BUCKET, "--lifecycle-configuration", json.dumps({"Rules": [rule]})
    s3(OFFSITE, KEYS["server"], *shorter, refused="nor changes for how long they stay")
    expect(versions(), before, "nothing changed in the storage")

    # Deleting a copy by hand needs no more than the key of the server.
    shell(f"{BACKUPS}/backup.sh", *FORGET.split()[1:])
    shell(f"{BACKUPS}/backup.sh", "check")
    expect(copies(), 1, "the key of the server takes the newest copy out of the list")
    expect_all_there(before, "and what it took out is only hidden")
    expect(restored(2, password), first, "the copy that stayed comes back the same")
    undo(before)
    expect(copies(), 2, "the key of the account brings the newest one back")

    # Whoever takes over the server tries to destroy everything.
    s3(OFFSITE, KEYS["server"], "put-object", *at, "--body", f"{WORK}/ruined")
    expect(delete("server", {(key, None) for key, _ in before[0]}), 0, "the key of the server hides all of it")
    expect(s3(OFFSITE, KEYS["account"], "list-objects-v2", "--bucket", BUCKET).get("Contents", []), [], "nothing is in sight")
    expect_all_there(before, "what had gone up is still there, the same")
    undo(before)
    expect(restored(3, password), second, "after it is brought back, the newest copy comes back the same")

    recent = snapshots()
    shell(f"{BACKUPS}/backup.sh", "backup", "--time", "2020-01-01 00:00:00", "/work/backup.sh")
    [old] = snapshots() - recent
    before = versions()
    write_env(BACKUPS, "server", password, days="7")
    expect(back_up()[0], 0, "the backup with KEEP_DAYS goes up")
    now = snapshots()
    expect((old in now, recent <= now, len(now)), (False, True, 3), "it takes out the old copy, and only that one")
    expect_all_there(before, "which is only hidden too")

    # The last one, because it changes the storage: the command that the key of the server was refused does work.
    s3(OFFSITE, KEYS["account"], *shorter)
    print("ok: the key of the account changes for how long they stay", flush=True)


def rehearse_the_storage_away(password):
    # On Mondays the first copy sends the summary.
    open(EMAILS, "w", encoding="utf-8").close()
    host = address(OFFSITE).removeprefix("http://")
    shell("docker", "stop", OFFSITE)
    started = time.time()
    code, said, states = back_up()
    print(f"it took {(time.time() - started) / 60:.1f} minutes to give up", flush=True)
    expect_that(code != 0, "without the storage the backup ends with an error")
    expect_that(f'Fatal: unable to open config file: Stat: Get "http://{host}/' in said and f"dial tcp {host}: connect: " in said,
                "because it did not reach the storage")
    expect_that(len(states) >= 12, f"restic was seen insisting: {len(states)} times")
    expect(set(states), {"running"}, "the files of the site go on all that time")
    with open(EMAILS, encoding="utf-8") as file:
        sent = file.read()
    expect(sent.count("https://api.resend.com/emails"), 1, "one e-mail goes out")
    expect_that('"to":"operation@example.com"' in sent and '"subject":"O backup falhou"' in sent,
                "to the operation, saying that it failed")
    expect([name for name in os.listdir(BACKUPS) if name.startswith("copy.")], [], "no open copy stays on the server")

    shell("docker", "start", OFFSITE)
    wait_for(OFFSITE)
    # It may have another address now.
    write_env(BACKUPS, "server", password)
    expect(back_up()[0], 0, "with the storage back, the next one goes up")
    expect(copies(), 2, "and the copy from before is still there")


def main():
    check_guide()
    if sys.argv[1:] == ["--check"]:
        print("every command of the guide was found")
        return
    [commit, scene] = sys.argv[1:]
    rehearsal.prepare([])
    with open(f"{WORK}/bin/curl", "w", encoding="utf-8") as file:
        file.write(f"#!/bin/sh\nprintf '%s\\n' \"$@\" >> {EMAILS}\ncat > /dev/null\n")
    rehearsal.compose("up", "-d", "--no-build", "--wait", "--quiet-pull", "imobflix-postgres", "imobflix-rustfs")
    wait_for_the_bucket()
    make_the_storage_apart()
    add_data("first")
    terminal, password = Terminal(), secrets.token_hex(32)
    terminal.run(PLAIN, ON, "curl -fsSL -o backup.sh", commit=commit)
    write_env(BACKUPS, "server", password)
    expect_that("backup finished" in terminal.run(PLAIN, ON, "./backup.sh init"), "the first copy went up")
    {"keys": rehearse_the_keys, "away": rehearse_the_storage_away}[scene](password)


if __name__ == "__main__":
    main()
