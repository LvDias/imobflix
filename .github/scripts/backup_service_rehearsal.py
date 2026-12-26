"""Turns the backup service on over the Compose of production, on a machine that is thrown away:
backup_service_rehearsal.py <folder of the version before the service> during|publish|limits|cut|away|lost, as root. Each scene
starts from nothing, so they run at the same time. All the data is invented and nothing leaves the machine.

`during`: people send and erase files while it copies. Nobody waits, and every file that the copied database mentions is in the copy.
`publish`: the version before, with an account and a file, becomes this one with the service off: same volumes, same rows. Then
the service is turned on over a database without its role, says why it does not copy, and copies after the role is created. A
copy asked for before a new version takes the site back to the version of before.
`limits`: off, one variable missing at a time, wrong values, and what its role, its key and its network do not allow.
A copy that lost its mark is made again when the service starts.
`cut`: killed halfway, replaced halfway, and two at the same time.
`away`: the storage, the database and the password fail, and a file fails once. One e-mail each, none for the file, and it goes on.
`lost`: a file is damaged in the middle, and two lose their content. Each copy is kept and says whose they are, and the guide
brings back the one of the complete copy and the one of a day in between. The third is in no copy: the account sends it again.

NOT PROVED here: B2 itself, how EasyPanel shows the log and passes COMPOSE_PROFILES, taking COMPOSE_PROFILES out with the service running, that Resend delivers, the hour of 03:30 and
the Mondays (backup_service_test.py does it, with a clock of its own), three years of photos, and the way back into production:
here the copy is only opened next to it. Of the files, the ones that the copied database is asked about are in the columns
`storage_key`; the content is compared for the customer files that the rehearsal sent.
"""
import hashlib
import json
import os
import re
import secrets
import subprocess
import sys
import tarfile
import threading
import time
from types import SimpleNamespace

import backup_offsite_rehearsal as offsite
import publish_rehearsal as publish
import restore_rehearsal as rehearsal
import start_from_zero_rehearsal as zero
from backup_offsite_rehearsal import BUCKET, KEYS, OFFSITE, production_key, s3, versions
from restore_rehearsal import FILES, LOST, ROOT, SITE, WORK, Person, container, expect, expect_that, new_cpf, pdf, psql, send, shell

SERVICE, NETWORK = "imobflix-backup", "imobflix_backup"
MINE = f"{ROOT}/.github/scripts/backup_service.compose.yml"
UP = ("up", "-d", "--no-build", "--wait", "--quiet-pull", "imobflix-caddy", "mailpit", SERVICE)
ENDED = r"^(?:backup finished: .*|ERRO: .*|a cópia do dia já existe)$"
VALUES = {
    "BACKUP_REPOSITORY": f"s3:http://{OFFSITE}:9000/{BUCKET}", "BACKUP_PASSWORD": secrets.token_hex(32),
    "BACKUP_KEY_ID": KEYS["server"][0], "BACKUP_KEY_SECRET": KEYS["server"][1],
    "BACKUP_FILES_SECRET": secrets.token_hex(16), "BACKUP_RESEND_KEY": secrets.token_hex(16),
}
ROLE_PASSWORD = secrets.token_hex(16)
LOGS = []

compose_command = rehearsal.compose_command
rehearsal.compose_command = lambda *arguments, folder=ROOT: compose_command(*(["-f", MINE] if folder == ROOT else []), *arguments, folder=folder)


# The service

def log(name=None):
    done = subprocess.run(["docker", "logs", name or container(SERVICE)], check=True, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    return done.stdout


def ends(name=None):
    return re.findall(ENDED, log(name), re.M)


def wait_for_the_end(before=0, minutes=45, name=None):
    """The next line that says how a copy ended. After one that was cut, the mark waits for its lock: 30 minutes, asked every 5."""
    for _ in range(minutes * 120):
        if len(found := ends(name)) > before:
            print(found[before], flush=True)
            return found[before]
        time.sleep(0.5)
    sys.exit(f"the copy did not end in {minutes} minutes:\n{log(name)}")


def is_copying():
    return "stream" in shell("docker", "top", container(SERVICE), "-eo", "pid,args")


def wait_until_it_copies():
    for _ in range(600):
        if is_copying():
            return
        time.sleep(0.1)
    sys.exit(f"no copy started:\n{log()}")


def set_and_deploy(**values):
    """In the panel, and then the button. The log of the container that goes away is kept, to look for secrets in it."""
    if shell("docker", "ps", "-aq", "--filter", f"label=com.docker.compose.service={SERVICE}").strip():
        LOGS.append(log())
    for name, value in values.items():
        rehearsal.turn(name, value)
    rehearsal.compose(*UP)


def copy_now(word, **values):
    set_and_deploy(BACKUP_NOW=word, **values)
    said = wait_for_the_end()
    expect_that(said.startswith("backup finished") and said.endswith(f"({word})"), f"the copy asked for as {word} finished")


def expect_failure(said, what):
    expect_that(said.startswith("ERRO") and what in said, f"the log says `{what}`")
    expect(shell("docker", "inspect", "-f", "{{.State.Status}} {{.RestartCount}}", container(SERVICE)).strip(), "running 0", "the container stays up")
    expect(send(f"{SITE}/api/health")[0], 200, "and so does the site")


def expect_no_secret():
    LOGS.append(log())
    written = "\n".join(LOGS)
    found = [name for name, value in {**VALUES, "POSTGRES_BACKUP_PASSWORD": ROLE_PASSWORD}.items()
             if name != "BACKUP_REPOSITORY" and value in written]
    expect(found, [], "no secret is in any log of the service")


def start(site_is_up=False):
    """The site with the service off, the storage apart, and the rest outside."""
    if not site_is_up:
        rehearsal.turn("FILE_UPLOADS_PER_PERSON_PER_DAY", "50000")
        rehearsal.turn("FILE_UPLOADS_PER_ACCOUNT_PER_DAY", "50001")
        rehearsal.turn("POSTGRES_BACKUP_PASSWORD", ROLE_PASSWORD)
        rehearsal.deploy()
    rehearsal.compose("build", SERVICE)
    zero.start_the_outside()
    offsite.make_the_storage_apart()
    shell("docker", "network", "connect", NETWORK, OFFSITE)


def account():
    ana = Person()
    ana.sign_up("Ana")
    ana.ok("POST", "/workspaces", {"name": "Conta Inventada", "document_type": "cpf", "document": new_cpf()})
    ana.sign_in()
    return ana


def fill_the_storage(small, large):
    """More than one page of the list, names that are hard to write, an empty file and one of 20 MB."""
    folder = f"{WORK}/invented"
    os.makedirs(folder)
    contents = {f"small/{number}.txt": f"file {number}".encode() for number in range(small)}
    contents |= {f"large/{number}.bin": os.urandom(3_000_000) for number in range(large)}
    contents |= {"ação + 100% (1)?&=.pdf": b"%PDF invented", "empty.txt": b"", "twenty.bin": os.urandom(20 * 1024 * 1024), "few.bin": os.urandom(4096)}
    for name, content in contents.items():
        os.makedirs(os.path.dirname(f"{folder}/{name}"), exist_ok=True)
        with open(f"{folder}/{name}", "wb") as file:
            file.write(content)
    [access, secret] = production_key()
    shell("aws", "--endpoint-url", offsite.address(container("imobflix-rustfs")), "s3", "cp", "--recursive", "--only-show-errors",
          folder, "s3://imobflix-private/invented", env={
              **os.environ, "AWS_ACCESS_KEY_ID": access, "AWS_SECRET_ACCESS_KEY": secret, "AWS_DEFAULT_REGION": "us-east-1",
              "AWS_REQUEST_CHECKSUM_CALCULATION": "when_required", "AWS_RESPONSE_CHECKSUM_VALIDATION": "when_required"})
    return {f"invented/{name}": hashlib.sha256(content).hexdigest() for name, content in contents.items()}


# The copy, opened with the key that only reads

def restic(*arguments, key="reader", **options):
    image = shell("docker", "inspect", "-f", "{{.Image}}", container(SERVICE)).strip()
    values = {"RESTIC_REPOSITORY": VALUES["BACKUP_REPOSITORY"], "RESTIC_PASSWORD": VALUES["BACKUP_PASSWORD"],
              "AWS_ACCESS_KEY_ID": KEYS[key][0], "AWS_SECRET_ACCESS_KEY": KEYS[key][1]}
    return subprocess.run(["docker", "run", "--rm", "--network", NETWORK, *(part for name in values for part in ("-e", name)), image,
                           "restic", "--no-cache", *(["--no-lock"] if key == "reader" else []), *arguments], check=True, env={**os.environ, **values}, **options)


def copies():
    return json.loads(restic("snapshots", "--json", stdout=subprocess.PIPE, text=True).stdout)


def newest():
    return max(copies(), key=lambda copy: copy["time"])


def words():
    """The words that asked for copies, without what each copy says about itself."""
    return sorted(tag for one in copies() for tag in one.get("tags") or [] if tag.startswith("now-"))


def take_out(word):
    """The dump goes to a file named as the word. The answer is the files of the storage, by name: content and type."""
    with open(f"{WORK}/{word}.tar", "wb") as file:
        restic("dump", "--tag", f"now-{word}", "latest", "/imobflix.tar", stdout=file)
    files = {}
    with tarfile.open(f"{WORK}/{word}.tar") as tar, open(f"{WORK}/{word}.dump", "wb") as dump:
        for entry in tar:
            content = tar.extractfile(entry).read()
            if entry.name.startswith("database/"):
                dump.write(content)
            elif entry.name == "check/missing.txt":
                expect(content, b"", f"{word}: the copy says that no file is missing")
            else:
                files[entry.name.removeprefix("files/")] = hashlib.sha256(content).hexdigest(), entry.pax_headers.get("SCHILY.xattr.user.mime_type")
    os.remove(f"{WORK}/{word}.tar")
    return files


def open_the_copy(word):
    """The database goes to another one, named as the word."""
    files = take_out(word)
    psql(f"CREATE DATABASE {word}")
    with open(f"{WORK}/{word}.dump", "rb") as dump:
        subprocess.run(["docker", "exec", "-i", container("imobflix-postgres"), "pg_restore", "-U", "imobflix", "-d", word, "--exit-on-error"],
                       stdin=dump, check=True)
    os.remove(f"{WORK}/{word}.dump")
    return files


def expect_same_database(word):
    tables = publish.columns()
    expect_that(len(tables) > 50, f"{len(tables)} tables to compare")

    def rows(database):
        return {table: psql(f"SELECT count(*), md5(coalesce(string_agg(r::text, E'\\n' ORDER BY r::text), '')) FROM (SELECT {names} FROM {table}) r", database)
                for table, names in tables.items()}
    expect(rows(word), rows("imobflix"), "every table of the copy has the same rows")


# The scenes

def during():
    start()
    ana = account()
    ana.ok("POST", "/dashboards", {"name": "Meu painel", "cards": [
        {"id": "lost", "kind": "numbers", "title": "Perdidos", "width": 4, "height": 3, "chart": "number",
         "source": "lost_deals", "measures": ["count"], "period": "this_month"},
        {"id": "goal", "kind": "formula", "title": "Meta", "width": 3, "height": 3, "text": "={lost}*2", "format": "number"}]})
    [arranged] = ana.ok("GET", "/dashboards")
    expect([card["id"] for card in arranged["cards"]], ["lost", "goal"], "Ana has a dashboard with a number and a formula")
    invented = fill_the_storage(small=1_200, large=150)
    sent, removed, answers, health, stop = {}, set(), [], [], threading.Event()

    def send_files():
        customer, number = None, 0
        while not stop.is_set():
            if number % 40 == 0:
                status, answer = ana.call("POST", "/contacts", {"name": "Lia Inventada", "whatsapp": f"629{secrets.randbelow(9 * 10**7) + 10**7}"})
                if status != 201:
                    answers.append((time.time(), 0, status, str(answer)[:300]))
                    return
                customer = answer["data"]["id"]
            number += 1
            content, began = pdf("rg"), time.time()
            status, answer = ana.call("POST", f"/contact-documents?kind=identity&contact_id={customer}", raw=content,
                                      headers={"X-File-Name": "rg.pdf", "Content-Type": "application/octet-stream"})
            answers.append((began, time.time() - began, status, "" if status == 201 else str(answer)[:300]))
            if status == 201:
                sent[answer["data"]["id"]] = hashlib.sha256(content).hexdigest()

    def remove_files():
        while not stop.wait(0.3):
            if left := [id for id in list(sent)[:-10] if id not in removed]:
                removed.add(left[0])
                status, answer = ana.call("DELETE", f"/contact-documents/{left[0]}")
                answers.append((time.time(), 0, status, "" if status in (200, 204) else str(answer)[:300]))

    def look():
        while not stop.wait(0.5):
            health.append(shell("docker", "inspect", "-f", "{{.State.Status}} {{.State.Health.Status}}", container("imobflix-rustfs")).strip())

    def without_silence(work):
        """A thread that falls ends alone, and what it stopped looking at would count as right."""
        try:
            work()
        except Exception as error:
            answers.append((time.time(), 0, 0, f"{work.__name__}: {type(error).__name__} {error}"))

    threads = [threading.Thread(target=without_silence, args=[work]) for work in (send_files, send_files, remove_files, look)]
    for thread in threads:
        thread.start()
    time.sleep(10)
    # The first Deploy with the service: what follows is measured on it too.
    set_and_deploy(COMPOSE_PROFILES="backup", **VALUES, BACKUP_NOW="one")
    wait_until_it_copies()
    began = time.time()
    expect_that(wait_for_the_end().endswith("(one)"), "the first copy finished")
    spans = [(began, time.time())]
    for word in ("two", "three"):
        set_and_deploy(BACKUP_NOW=word)
        wait_until_it_copies()
        began = time.time()
        expect_that(wait_for_the_end().endswith(f"({word})"), f"the copy asked for as {word} finished")
        spans.append((began, time.time()))
    stop.set()
    for thread in threads:
        thread.join()

    expect([answer for answer in answers if answer[3]], [], f"none of the {len(answers)} requests was refused")
    inside = [answer for answer in answers if answer[2] == 201 and any(start <= answer[0] <= end for start, end in spans)]
    print(f"MEASURED: copies of {', '.join(f'{end - start:.1f} s' for start, end in spans)}; {len(inside)} files sent during them, "
          f"the slowest in {max(answer[1] for answer in inside):.2f} s; the slowest of all {max(answer[1] for answer in answers):.2f} s", flush=True)
    expect_that(len(inside) >= 30, "enough files were sent during the copies")
    expect_that(max(answer[1] for answer in inside) < 10, "nobody waited 10 seconds")
    expect(set(health), {"running healthy"}, "the storage of the files was never paused nor unhealthy")

    for word in ("one", "two", "three"):
        files = open_the_copy(word)
        rows = [row.split("|") for row in psql("SELECT id, workspace_id || '/' || storage_key, content_type FROM customers.contact_documents "
                                               "WHERE deleted_at IS NULL", word).split("\n")]
        gone = {id for id, name, _ in rows if name not in files}
        expect_that(gone <= removed, f"{word}: of {len(rows)} files that the database mentions, only {len(gone)} erased meanwhile are missing")
        different = [id for id, name, kind in rows if name in files and files[name] != (sent[id], kind)]
        expect(different, [], f"{word}: and the others are whole, with the same type")
        expect({name: files.get(name, (None,))[0] for name in invented}, invented, f"{word}: so are the {len(invented)} of the storage")
        tables = psql("SELECT format('%I.%I', table_schema, table_name) FROM information_schema.columns c JOIN information_schema.tables t "
                      "USING (table_schema, table_name) WHERE t.table_type = 'BASE TABLE' AND column_name IN ('storage_key', 'workspace_id') "
                      "GROUP BY 1 HAVING count(*) = 2 ORDER BY 1", word).split("\n")
        print(f"tables with files: {', '.join(tables)}", flush=True)
    expect([len(re.findall(r"arquivos copiados: \d+; listados e não entregues: \d+", text)) for text in [*LOGS, log()]], [1, 1, 1],
           "the log says how many files each copy has, and how many were gone when it got to them")

    publish.rows_at_rest(publish.columns())
    copy_now("still")
    listed = s3(container("imobflix-rustfs"), production_key(), "list-objects-v2", "--bucket", "imobflix-private")["Contents"]
    expect(set(open_the_copy("still")), {one["Key"] for one in listed}, "with nobody using it, the copy has the files of the storage, no more and no less")
    expect_same_database("still")
    of_the_copy = psql("SELECT json_build_object('name', name, 'cards', cards) FROM dashboards.dashboards", "still")
    expect(json.loads(of_the_copy), {name: arranged[name] for name in ("name", "cards")}, "the dashboard of the copy has the same name, cards and formula")
    expect_no_secret()


def volumes():
    return {service: sorted(one["Name"] for one in json.loads(shell("docker", "inspect", "-f", "{{json .Mounts}}", container(service)))
                            if one["Type"] == "volume") for service in ("imobflix-postgres", "imobflix-rustfs")}


def off_and_on(before):
    publish.shutil.copytree(f"{before}/deploy", f"{publish.SITE_FOLDER}/deploy")
    rehearsal.deploy(publish.SITE_FOLDER)
    ana = account()
    customer, content = ana.customer("Lia Inventada"), pdf("rg")
    document = ana.upload(f"/contact-documents?kind=identity&contact_id={customer}", "rg.pdf", content)["id"]
    tables = publish.columns()
    had, rows = volumes(), publish.rows_at_rest(tables)

    print("\n=== This version, with the service off", flush=True)
    expect_that(SERVICE not in shell(*rehearsal.compose_command("config", "--services")).split(), "a Deploy has nothing of the service")
    # The role is asked for even with the service off, but this database already exists.
    rehearsal.turn("POSTGRES_BACKUP_PASSWORD", ROLE_PASSWORD)
    down, stop = [], threading.Event()

    def visit():
        while not stop.wait(0.1):
            try:
                is_up = send(f"{SITE}/api/health")[0] == 200
            except OSError:
                is_up = False
            if not is_up:
                down.append(time.time())

    visitor = threading.Thread(target=visit)
    visitor.start()
    rehearsal.deploy()
    time.sleep(3)
    stop.set()
    visitor.join()
    print(f"MEASURED: the site was away for {down[-1] - down[0] if down else 0:.1f} s", flush=True)
    expect(volumes(), had, "Postgres and the storage have the same volumes")
    publish.expect_same_rows(rows, publish.rows_at_rest(tables), "and the same rows", publish.ROUTINES)
    expect(ana.call("POST", "/sessions/refresh")[0], 204, "the session goes on")
    expect(rehearsal.digest(ana.ok("POST", f"/contact-documents/{document}/reveals")["url"]), hashlib.sha256(content).hexdigest(), "the file opens, the same")
    expect(shell("docker", "ps", "-aq", "--filter", f"label=com.docker.compose.service={SERVICE}").strip(), "", "the service does not exist")

    print("\n=== On, over a database without its role", flush=True)
    start(site_is_up=True)
    running = [container(service) for service in ("imobflix-api", "imobflix-caddy", "imobflix-postgres", "imobflix-rustfs")]
    set_and_deploy(COMPOSE_PROFILES="backup", **VALUES)
    expect_that(SERVICE in shell(*rehearsal.compose_command("config", "--services")).split(), "now a Deploy has the service")
    expect_failure(wait_for_the_end(minutes=12), "restic backup: 1")
    expect_that("o papel imobflix_backup não existe" in log(), "and what to do about the role")
    expect(copies(), [], "there is no copy")
    shell("docker", "exec", container("imobflix-postgres"), "/docker-entrypoint-initdb.d/roles.sh")
    shell("docker", "restart", container(SERVICE))
    expect_that(wait_for_the_end(before=1).startswith("backup finished"), "after the role is created, it copies")
    now = [container(service) for service in ("imobflix-api", "imobflix-caddy", "imobflix-postgres", "imobflix-rustfs")]
    expect(now, running, "to turn it on created no other container again")

    print("\n=== A copy asked for before a new version", flush=True)
    copy_now("previous")
    kept = publish.rows_at_rest(tables)
    # What a new version does to the database: a migration that the version of before does not know, and rows it wrote.
    psql("INSERT INTO kernel._sqlx_migrations (version, description, success, checksum, execution_time) VALUES (99991231235959, 'invented', true, '\\x00', 1)")
    ana.sign_in()  # the session lasts 15 minutes
    ana.customer("Rui Inventado")
    try:
        rehearsal.deploy(publish.SITE_FOLDER)
        sys.exit("the version of before accepted the database of the new one")
    except subprocess.CalledProcessError:
        print("ok: without the copy, the version of before refuses the database", flush=True)
    take_out("previous")
    # The service first: it would copy half a database, or hold the exchange.
    shell("docker", "stop", container(SERVICE))
    shell("docker", "stop", container("imobflix-api"))
    psql("DROP DATABASE imobflix WITH (FORCE)", "postgres")
    with open(f"{WORK}/previous.dump", "rb") as dump:
        subprocess.run(["docker", "exec", "-i", container("imobflix-postgres"), "pg_restore", "-U", "imobflix", "-d", "postgres", "--create", "--exit-on-error"],
                       stdin=dump, check=True)
    rehearsal.deploy(publish.SITE_FOLDER)
    publish.expect_same_rows(kept, publish.rows_at_rest(tables), "with the copy, the version of before is on the air with the rows of before", publish.ROUTINES)
    ana.sign_in()
    expect([one["name"] for one in ana.ok("GET", "/contacts?per_page=100")], ["Lia Inventada"], "Ana signs in and reads what she had")
    expect(rehearsal.digest(ana.ok("POST", f"/contact-documents/{document}/reveals")["url"]), hashlib.sha256(content).hexdigest(), "and her file opens")
    expect_that(ask_as_the_service("SELECT 1").returncode == 0, "the role of the service still enters the database")
    expect_no_secret()


def ask_as_the_service(sql):
    return subprocess.run(["docker", "exec", "-e", f"PGPASSWORD={ROLE_PASSWORD}", "-e", "PGOPTIONS=-c default_transaction_read_only=off", container("imobflix-postgres"), "psql", "-h", "127.0.0.1", "-U",
                           "imobflix_backup", "-d", "imobflix", "-v", "ON_ERROR_STOP=1", "-Atc", sql], capture_output=True, text=True)


def reaches(address, port):
    code = f"import socket; socket.create_connection(('{address}', {port}), 3)"
    return subprocess.run(["docker", "exec", container(SERVICE), "python3", "-c", code], capture_output=True).returncode == 0


def limits():
    start()
    ana = account()
    found = re.findall(r"Max open files\s+(\d+)\s+(\d+)", rehearsal.Terminal().run(rehearsal.DEPLOY, rehearsal.CHECK, "open files"))
    expect(found, [("20000", "20000")] * 3, "the API, the site and Caddy may each keep 20,000 files open")
    print("\n=== Off, and badly set", flush=True)
    set_and_deploy(COMPOSE_PROFILES="backup")
    time.sleep(3)
    expect(log().strip(), "cópia: desligada", "without its variables it only says that it is off")
    for name in VALUES:
        set_and_deploy(**{**VALUES, name: ""})
        expect_failure(wait_for_the_end(), f"falta {name}")
    for name, value in (("BACKUP_KEEP_DAYS", "a"), ("BACKUP_KEEP_DAYS", "0"), ("BACKUP_KEEP_DAYS", "6"), ("BACKUP_REPOSITORY", "/tmp/copies"), ("BACKUP_NOW", "a b")):
        set_and_deploy(**{**VALUES, "BACKUP_KEEP_DAYS": "", "BACKUP_NOW": "", name: value})
        expect_failure(wait_for_the_end(), name)
    expect(versions(), ({}, set()), "nothing was sent to the storage")
    zero.MESSAGES.clear()

    print("\n=== What it may reach", flush=True)
    copy_now("first", **VALUES, BACKUP_KEEP_DAYS="")
    subjects = [message["subject"] for message in zero.MESSAGES]
    expect(subjects.count("A cópia de segurança está ligada"), 1, "the first copy sends one e-mail")
    found = json.loads(shell("docker", "inspect", container(SERVICE)))[0]
    expect([one["Destination"] for one in found["Mounts"]], ["/rehearsal/ca.pem"], "it has no volume and no socket of Docker, only the certificate of the rehearsal")
    expect((found["Config"]["User"], found["HostConfig"]["Privileged"], found["HostConfig"]["PortBindings"] or {}, list(found["NetworkSettings"]["Networks"])),
           ("65534", False, {}, [NETWORK]), "it is a common user, without ports, in its own network")
    expect((found["HostConfig"]["Memory"], found["HostConfig"]["NanoCpus"], found["HostConfig"]["ReadonlyRootfs"]), (1024**3, 10**9, True),
           "with 1 GB, one processor and a disk that only reads")
    config = json.loads(shell(*rehearsal.compose_command("config", "--format", "json")))["services"]
    expect({name for name, one in config.items() if "backup" in (one.get("networks") or {})}, {SERVICE, "imobflix-postgres", "imobflix-rustfs"}, "nobody else is in that network")
    expect((reaches("imobflix-postgres", 5432), reaches("imobflix-rustfs", 9000)), (True, True), "it reaches the database and the files")
    for service, port in (("imobflix-api", 8080), ("imobflix-web", 3000), ("imobflix-caddy", 80)):
        address = shell("docker", "inspect", "-f", '{{(index .NetworkSettings.Networks "imobflix_default").IPAddress}}', container(service)).strip()
        expect((reaches(service, port), reaches(address, port)), (False, False), f"and not {service}")
    others = [id for id in shell("docker", "ps", "-aq", "--filter", "label=com.docker.compose.project=imobflix").split() if not container(SERVICE).startswith(id)]
    expect([id for id in others if VALUES["BACKUP_PASSWORD"] in shell("docker", "inspect", id)], [], "nobody else has the password of the copies")

    print("\n=== The key of the files", flush=True)
    storage = container("imobflix-rustfs")
    s3(storage, production_key(), "put-object", "--bucket", "imobflix-private", "--key", "invented/one", "--body", f"{ROOT}/Makefile")
    s3(storage, production_key(), "create-bucket", "--bucket", "another")
    s3(storage, production_key(), "put-object", "--bucket", "another", "--key", "one", "--body", f"{ROOT}/Makefile")
    mine, one = (SERVICE, VALUES["BACKUP_FILES_SECRET"]), ("--bucket", "imobflix-private", "--key", "invented/one")
    expect_that(s3(storage, mine, "list-objects-v2", "--bucket", "imobflix-private")["Contents"], "it lists")
    s3(storage, mine, "get-object", *one, f"{WORK}/read")
    s3(storage, mine, "put-object", *one, "--body", f"{ROOT}/Makefile", refused="it does not write")
    s3(storage, mine, "delete-object", *one, refused="nor erase")
    s3(storage, mine, "get-object", "--bucket", "another", "--key", "one", f"{WORK}/read", refused="nor read another bucket")
    api, old = container("imobflix-api"), VALUES["BACKUP_FILES_SECRET"]
    VALUES["BACKUP_FILES_SECRET"] = secrets.token_hex(16)
    copy_now("changed", BACKUP_FILES_SECRET=VALUES["BACKUP_FILES_SECRET"])
    done = subprocess.run(["aws", "--endpoint-url", offsite.address(storage), "s3api", "list-objects-v2", "--bucket", "imobflix-private"], capture_output=True,
                          env={**os.environ, "AWS_ACCESS_KEY_ID": SERVICE, "AWS_SECRET_ACCESS_KEY": old, "AWS_DEFAULT_REGION": "us-east-1"})
    expect_that(done.returncode, "after the key is changed, the old one opens nothing")
    expect(container("imobflix-api"), api, "the API was not created again")
    ana.sign_in()  # the session lasts 15 minutes
    document = ana.upload(f"/contact-documents?kind=identity&contact_id={ana.customer('Lia Inventada')}", "rg.pdf", pdf("rg"))["id"]
    expect(send(ana.ok("POST", f"/contact-documents/{document}/reveals")["url"])[0], 200, "and its key still writes and reads")

    done = subprocess.run(rehearsal.compose_command("run", "--rm", "--no-deps", "-e", f"S3_ACCESS_KEY={SERVICE}", "imobflix-rustfs-key"), capture_output=True, text=True)
    expect_that(done.returncode and "must not be imobflix-backup" in done.stderr + done.stdout, "the API cannot take the name of the key of the backup")

    print("\n=== The role of the database", flush=True)
    expect(ask_as_the_service("SELECT count(*) FROM auth.users").stdout.strip(), "1", "it reads")
    for sql in ("INSERT INTO customers.labels (name) VALUES ('x')", "UPDATE auth.users SET name = 'x'", "DELETE FROM audit.records",
                "DROP TABLE auth.users", "CREATE TABLE public.mine (id int)", "CREATE ROLE mine"):
        done = ask_as_the_service(sql)
        expect_that(done.returncode and re.search("permission denied|must be owner", done.stderr), f"refused: {sql}")
    psql("SET ROLE imobflix_owner; CREATE TABLE kernel.invented (id int); INSERT INTO kernel.invented VALUES (7)")
    copy_now("migration")
    open_the_copy("migration")
    expect(psql("SELECT id FROM kernel.invented", "migration"), "7", "a table of a new migration is in the copy")

    print("\n=== The key of the server, in the storage apart", flush=True)
    before = versions()
    expect(offsite.delete("server", before[0]), len(before[0]), "it erases nothing for good")
    expect(versions(), before, "and nothing changed there")
    print("\n=== Asked for once", flush=True)
    shell("docker", "restart", container(SERVICE))
    expect(wait_for_the_end(before=1), "a cópia do dia já existe", "to start again does not repeat the copy that was asked for")
    print("\n=== A copy without its mark, as one that was cut before it", flush=True)
    had, ended = copies(), len(ends())
    marked = newest()
    restic("tag", "--remove", "complete", marked["id"], key="server")
    expect((len(copies()), newest().get("tags"), newest()["time"]), (len(had), ["now-migration"], marked["time"]), "it stays, with its hour and without the mark")
    shell("docker", "restart", container(SERVICE))
    said = wait_for_the_end(before=ended)
    expect_that(said.startswith("backup finished") and said.endswith("(migration)"), "to start again makes another one, and finishes it")
    expect_that("a última cópia ficou sem marca: fazendo outra" in log(), "and says why")
    expect((len(copies()), sorted(newest()["tags"])), (len(had) + 1, ["complete", "now-migration"]), "the new one is kept, with its mark")
    shell("docker", "restart", container(SERVICE))
    expect(wait_for_the_end(before=ended + 1), "a cópia do dia já existe", "and the next start makes no other")
    set_and_deploy(**dict.fromkeys(VALUES, ""), BACKUP_NOW="")
    time.sleep(3)
    expect(log().strip(), "cópia: desligada", "and it is turned off from the panel")
    expect_no_secret()


def cut():
    start()
    account()
    invented = fill_the_storage(small=20, large=250)
    copy_now("first", COMPOSE_PROFILES="backup", **VALUES)
    had = {one["id"] for one in copies()}

    print("\n=== Killed halfway", flush=True)
    set_and_deploy(BACKUP_NOW="killed")
    wait_until_it_copies()
    time.sleep(1)
    expect_that(is_copying(), "it is copying")
    shell("docker", "kill", "--signal", "KILL", container(SERVICE))
    expect({one["id"] for one in copies()}, had, "half a copy is not in the list")
    # The paths where the rehearsal and Docker mount something.
    left = [line for line in shell("docker", "diff", container(SERVICE)).split("\n") if line and not re.search(r" /(rehearsal|dev|etc|proc|sys|run|tmp)(/|$)", line)
            and line not in ("C /usr", "C /usr/sbin", "A /usr/sbin/docker-init")]
    expect(left, [], "and nothing is left on the disk of the server")
    files = open_the_copy("first")
    expect({name: files.get(name, (None,))[0] for name in invented}, invented, "the one of before opens, with every file")
    rehearsal.compose(*UP)
    expect_that(wait_for_the_end().endswith("(killed)"), "started again, it makes the copy that is missing, with nobody unlocking anything")
    expect(shell("docker", "exec", container(SERVICE), "ls", "-A", "/tmp").strip(), "", "and leaves nothing behind")

    print("\n=== Replaced halfway, by a Deploy", flush=True)
    set_and_deploy(BACKUP_NOW="replaced")
    wait_until_it_copies()
    # Slower, so that it does not finish before the Deploy takes it away.
    shell("docker", "update", "--cpus", "0.05", container(SERVICE))
    copy_now("replacing")
    expect(words(), ["now-first", "now-killed", "now-replacing"], "only what finished is in the list")

    print("\n=== Two at the same time, both cleaning", flush=True)
    LOGS.append(log())
    values = {**VALUES, "BACKUP_KEEP_DAYS": "7", "BACKUP_NOW": "other", "POSTGRES_BACKUP_PASSWORD": ROLE_PASSWORD, "FILES_URL": "http://imobflix-rustfs:9000",
              "EMAIL_FROM": "operation@example.com", "ALERT_EMAIL": "operation@example.com", "SSL_CERT_FILE": "/rehearsal/ca.pem"}
    image = shell("docker", "inspect", "-f", "{{.Image}}", container(SERVICE)).strip()
    shell("docker", "run", "-d", "--name", "second", "--init", "--read-only", "--tmpfs", "/tmp", "--network", NETWORK, "--add-host", "api.resend.com:host-gateway",
          "-v", f"{WORK}/ca.pem:/rehearsal/ca.pem:ro", *(part for name in values for part in ("-e", name)), image, env={**os.environ, **values})
    set_and_deploy(BACKUP_NOW="mine", BACKUP_KEEP_DAYS="7")
    for name in (None, "second"):
        expect_that(wait_for_the_end(name=name).startswith("backup finished"), "one of the two finished")
    # One waits for the other, 5 minutes at a time, and both for the lock of a copy that was cut.
    for _ in range(540):
        cleaned = [bool(re.search("^(limpeza das cópias antigas: feita|AVISO: .*)$", log(name), re.M)) for name in (None, "second")]
        if all(cleaned):
            break
        time.sleep(5)
    expect(cleaned, [True, True], "both cleanings ended")
    expect(re.findall("^(?:ERRO|AVISO).*", log() + log("second"), re.M), [], "neither failed, also in the cleaning")
    LOGS.append(log("second"))
    expect({tag for one in copies() for tag in one["tags"]} - set(words()), {"complete"}, "all of them complete")
    expect(words(), ["now-first", "now-killed", "now-mine", "now-other", "now-replacing"], "every copy is there")
    restic("check", "--read-data")
    print("ok: and the storage is whole, with every piece read", flush=True)
    expect_no_secret()


def away():
    start()
    zero.MESSAGES.clear()
    print("\n=== The storage is off", flush=True)
    shell("docker", "stop", OFFSITE)
    set_and_deploy(COMPOSE_PROFILES="backup", **VALUES, BACKUP_NOW="late")
    began = time.time()
    said = wait_for_the_end(minutes=30)
    print(f"MEASURED: it gave up after {(time.time() - began) / 60:.1f} minutes", flush=True)
    expect_failure(said, "restic snapshots")
    expect_one_email()

    print("\n=== The database is off", flush=True)
    shell("docker", "start", OFFSITE)
    offsite.wait_for(OFFSITE)
    postgres = container("imobflix-postgres")
    shell("docker", "stop", postgres)
    shell("docker", "restart", container(SERVICE))
    said = wait_for_the_end(before=1, minutes=12)
    expect(log().count("Nova tentativa"), 2, "it tried three times")
    shell("docker", "start", postgres)
    # Its health asks the database, and a Deploy gives up on a container that is still unhealthy.
    for _ in range(60):
        if shell("docker", "inspect", "-f", "{{.State.Health.Status}}", container("imobflix-api")).strip() == "healthy":
            break
        time.sleep(1)
    rehearsal.deploy()
    expect_failure(said, "restic backup: 1")
    expect_one_email()
    expect(copies(), [], "there is no copy without the database")

    print("\n=== The files are away for a moment", flush=True)
    # Not by a Deploy, which would put the storage back in the network.
    storage = container("imobflix-rustfs")
    shell("docker", "network", "disconnect", NETWORK, storage)
    shell("docker", "restart", container(SERVICE))
    for _ in range(120):
        if log().count("Nova tentativa") == 3:
            break
        time.sleep(1)
    expect((log().count("Nova tentativa"), len(ends())), (3, 2), "the first try fails, and nothing is given up")
    shell("docker", "network", "connect", "--alias", "imobflix-rustfs", NETWORK, storage)
    expect_that(wait_for_the_end(before=2).endswith("(late)"), "the second try makes the copy that was asked for")
    expect([message["subject"] for message in zero.MESSAGES if "falhou" in message["subject"]], [], "and nobody is told of a failure")

    print("\n=== Another password", flush=True)
    zero.MESSAGES.clear()
    had = len(copies())
    set_and_deploy(BACKUP_PASSWORD=secrets.token_hex(32), BACKUP_NOW="wrong")
    expect_failure(wait_for_the_end(), "restic snapshots: 12")
    expect_one_email()
    expect(len(copies()), had, "the copy of before is still there")
    expect_no_secret()


def in_the_disk(path, change):
    """Behind the back of the storage: the list stays, and the content of the file changes or goes. That of a small file may
    be at the end of its xl.meta, without any part."""
    here = f"find /data -path '*imobflix-private/{path}/*' -type f -name"
    find = f"found=$({here} 'part.*'); [ -n \"$found\" ] || found=$({here} xl.meta); ls -l $found; [ \"$(echo \"$found\" | grep -c .)\" = 1 ] && "
    print(shell("docker", "run", "--rm", "--volumes-from", container("imobflix-rustfs"), "--user", "0", "--entrypoint", "sh",
                shell("docker", "inspect", "-f", "{{.Image}}", container("imobflix-postgres")).strip(), "-c", find + change), flush=True)


def what_the_storage_answers(path):
    code = ("import hashlib, sys; sys.path.insert(0, '/opt'); import backup\n"
            "try:\n"
            "    answer = backup.get('/imobflix-private/' + sys.argv[1])\n"
            "    print(answer.status, 'with', answer.headers['Content-Length'], 'bytes announced', end=': ')\n"
            "    print('whole,', hashlib.sha256(answer.read()).hexdigest())\n"
            "except Exception as error:\n"
            "    print(type(error).__name__, error)")
    return shell("docker", "exec", container(SERVICE), "python3", "-c", code, path).strip()


def lost():
    start()
    fill_the_storage(small=20, large=2)
    ana = account()
    sent = {}

    def send_document(who):
        customer, content = ana.customer(f"{who} Inventada"), pdf("rg") + os.urandom(5_000_000)
        id = ana.upload(f"/contact-documents?kind=identity&contact_id={customer}", "rg.pdf", content)["id"]
        path = psql(f"SELECT workspace_id || '/' || storage_key FROM customers.contact_documents WHERE id = '{id}'")
        sent[who] = SimpleNamespace(id=id, customer=customer, path=path, digest=hashlib.sha256(content).hexdigest())

    def expect_incomplete(word, whose, cited):
        """A copy asked for in the panel. It is kept, and says whose files it misses."""
        had = len(copies())
        zero.MESSAGES.clear()
        set_and_deploy(BACKUP_NOW=word)
        said = wait_for_the_end()
        print("MEASURED: " + "\nMEASURED: ".join(re.findall(".*o armazenamento.*|.*listados e não entregues.*", log())), flush=True)
        expect_failure(said, f"cópia incompleta, faltam {len(whose)} de {cited} arquivos")
        expect_one_email("Cópia incompleta: faltam arquivos")
        expect((len(copies()), sorted(newest()["tags"])), (had + 1, ["incomplete", f"now-{word}"]), "the copy is kept, and says that it misses files")
        # restic writes `subprocess …:` before what the stream says.
        expect(sorted(re.findall(r"falta: documento de cliente; conta [0-9a-f-]{36}; cliente ([0-9a-f-]{36})$", log(), re.M)),
               sorted(sent[who].customer for who in whose), "the log says whose they are, by the ids")
        expect([one.path for one in sent.values() if one.path in log() or one.id in log()], [], "and not the name of any file")

    send_document("Lia")
    copy_now("whole", COMPOSE_PROFILES="backup", **VALUES)
    send_document("Rui")

    print("\n=== A file damaged in the second block", flush=True)
    in_the_disk(sent["Lia"].path, "dd if=/dev/urandom of=$found bs=1 seek=1500000 count=64 conv=notrunc")
    print(f"MEASURED: for the damaged file the storage answers {what_the_storage_answers(sent['Lia'].path)}", flush=True)
    expect_incomplete("middle", ["Lia"], 2)

    print("\n=== Two more lose their content, and one of them was never in a copy", flush=True)
    ana.sign_in()  # the session lasts 15 minutes
    send_document("Eva")
    for who in ("Rui", "Eva"):
        in_the_disk(sent[who].path, "rm $found")
        print(f"MEASURED: for a file without its content the storage answers {what_the_storage_answers(sent[who].path)}", flush=True)
    listed = {one["Key"] for one in s3(container("imobflix-rustfs"), production_key(), "list-objects-v2", "--bucket", "imobflix-private")["Contents"]}
    print(f"MEASURED: it still lists {len({one.path for one in sent.values()} & listed)} of the 3", flush=True)

    print("\n=== The way back, by the guide", flush=True)
    expect_incomplete("list", ["Lia", "Rui", "Eva"], 3)
    ids = {tag: one["short_id"] for one in copies() for tag in one["tags"] if tag.startswith("now-")}
    terminal, everything = rehearsal.Terminal(), {one.path for one in sent.values()}
    # Outside the rehearsal the storage of the copies has a public address.
    address = f"s3:{offsite.address(OFFSITE)}/{BUCKET}"
    terminal.run(rehearsal.PLAIN, LOST, "mkdir -p /opt/imobflix-backup/lost",
                 instead={"> service.env": f"| sed 's#^BACKUP_REPOSITORY=.*#BACKUP_REPOSITORY={address}#' > service.env"})

    def paths_in(name):
        with open(f"{terminal.folder}/restored/{name}", encoding="utf-8") as file:
            return set(file.read().split())

    answer = terminal.run(rehearsal.PLAIN, LOST, "get <newest id>", newest_id=ids["now-list"])
    expect_that("ATENÇÃO: faltam 3 arquivos nesta cópia" in answer, "the newest copy says what it misses")
    expect(paths_in("wanted.txt"), everything, "the list has the three")
    for word, who in (("whole", "Lia"), ("middle", "Rui")):
        answer = terminal.run(rehearsal.PLAIN, LOST, "get <id>", id=ids[f"now-{word}"])
        expect_that("arquivos de volta: 1;" in answer, f"the copy `{word}` brings one file back, and no piece of another")
        expect(set(re.findall("^não está na cópia: (.*)$", answer, re.M)), everything - {sent[who].path}, "and names the other two")
    expect((paths_in("missing.txt"), paths_in("wanted.txt")), ({sent["Lia"].path}, everything), "the list of the last copy took the place of the first, and `wanted.txt` stays")
    ana.sign_in()
    for who in ("Lia", "Rui"):
        opened = rehearsal.digest(ana.ok("POST", f"/contact-documents/{sent[who].id}/reveals")["url"])
        expect(opened, sent[who].digest, f"the file of {who} opens, the same")

    print("\n=== The one that no copy has", flush=True)
    expect_incomplete("after", ["Eva"], 3)
    ana.sign_in()
    again = ana.upload(f"/contact-documents?kind=identity&contact_id={sent['Eva'].customer}", "rg.pdf", pdf("rg"))["id"]
    expect(ana.call("DELETE", f"/contact-documents/{sent['Eva'].id}")[0] in (200, 204), True, "the account sends it again and removes the lost one")
    copy_now("back")
    expect(sorted(newest()["tags"]), ["complete", "now-back"], "nothing is missing any more")
    expect(psql(f"SELECT count(*) FROM customers.contact_documents WHERE deleted_at IS NULL AND id IN ('{again}', '{sent['Eva'].id}')"), "1", "and only the new one is there")
    terminal.run(rehearsal.PLAIN, LOST, "docker rmi imobflix-restore")

    print("\n=== A large file damaged in the first block, and a small one", flush=True)
    damaged = {"invented/large/0.bin": "1000", "invented/few.bin": "$(($(stat -c %s $found) - 1000))"}
    for path, place in damaged.items():
        in_the_disk(path, f"dd if=/dev/urandom of=$found bs=1 seek={place} count=64 conv=notrunc")
        print(f"MEASURED: for {path} the storage answers {what_the_storage_answers(path)}", flush=True)
    listed = {one["Key"] for one in s3(container("imobflix-rustfs"), production_key(), "list-objects-v2", "--bucket", "imobflix-private")["Contents"]}
    print(f"MEASURED: it still lists {len(damaged.keys() & listed)} of the 2", flush=True)
    # The database mentions neither of them, so the copy is complete. An answer that undoes it is seen here.
    copy_now("damaged")
    delivered = take_out("damaged")
    expect(sorted(damaged.keys() & delivered.keys()), [], "neither is in the copy, whole or in pieces")
    expect(os.path.exists("/opt/imobflix-backup/lost"), False, "the folder with the copies left the disk")
    expect_no_secret()


def expect_one_email(subject="O backup falhou"):
    time.sleep(2)
    [message, *more] = zero.MESSAGES or [None]
    expect(more, [], "one e-mail goes out")
    expect((message["subject"], message["key"]), (subject, VALUES["BACKUP_RESEND_KEY"]), f"it says `{subject}`")
    expect([name for name, value in VALUES.items() if value in message["text"]], [], "with no secret in it")
    zero.MESSAGES.clear()


def main():
    [before, scene] = sys.argv[1:]
    rehearsal.prepare([])
    {"during": during, "publish": lambda: off_and_on(before), "limits": limits, "cut": cut, "away": away, "lost": lost}[scene]()
    print(f"\nThe scene {scene} is over: all of it as expected.")


if __name__ == "__main__":
    main()
