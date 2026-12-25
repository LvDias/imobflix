"""Measures the memory of the API of deploy/compose.prod.yml: measure_everything.py <photo> <summary>, as root.

Only everything at the same time: each part alone was measured in the run 51735696020. All the data is invented.
Any error ends the run at once, with the table of what was measured until then.
Not measured: the chat, the package of a broker who left (both off) and the small requests, which enter as a sum.
"""
import http.client
import itertools
import json
import os
import random
import re
import secrets
import subprocess
import sys
import threading
import time
import traceback
import urllib.parse
import uuid
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SITE = "http://localhost:3400"
MB = 1024 * 1024
LIMIT_MB = 3072
GOAL_MB = int(LIMIT_MB / 1.25)
# bodies.rs: 400 requests of 256 KB and 2,000 of 16 KB arriving at the same time.
SMALL_REQUESTS_MB = (400 * 256 + 2_000 * 16) // 1024
PEOPLE, UPLOADERS, READERS = 8, 5, 16
# The peak is the one when it stops growing: the worst moment of a photo has to meet the worst one of the rest.
STEADY_TURNS, STEADY_MB, LEAST_PHOTOS = 12, 25, 8
# Among them. The drawing of a floor plan is the same picture: what takes the memory is opening it, and only what it is saved
# with changes, a better quality first and the one of a photo when that does not fit.
LEAST_DRAWINGS, PLANS = 4, 4
MOST_TURNS, MOST_SECONDS, DEADLINE = 80, 9 * 60, 14 * 60
UPLOADS = UPLOADERS * 2
FILE = b"%PDF-1.7 " + random.randbytes(20 * MB - 9)
with open(sys.argv[1], "rb") as photo_file:
    PHOTO = photo_file.read()


def shell(*command):
    done = subprocess.run(command, capture_output=True, text=True, timeout=120)
    if done.returncode:
        raise RuntimeError(f"{command[:3]}: {done.returncode} {done.stderr.strip()[-600:]}")
    return done.stdout.strip()


def container(service):
    return shell("docker", "ps", "-aq", "--filter", f"label=com.docker.compose.service={service}")


def psql(sql):
    return shell("docker", "exec", container("imobflix-postgres"), "psql", "-U", "imobflix", "-d", "imobflix",
                 "-v", "ON_ERROR_STOP=1", "-Atc", sql)


def start_the_stack():
    with open(f"{ROOT}/deploy/compose.prod.yml", encoding="utf-8") as file:
        required = set(re.findall(r"\$\{(\w+):\?\}", file.read()))
    values = {name: secrets.token_hex(32 if name.startswith("AUTH_") else 16) for name in required}
    values |= {name: secrets.token_hex(8) for name in required if name.endswith("ACCESS_KEY")}
    values |= {name: "operation@example.com" for name in required if name.endswith("EMAIL") or name == "EMAIL_FROM"}
    # As "Before turning on the photos of properties" says, in deploy.md.
    values |= {"WEB_URL": SITE, "S3_PUBLIC_ENDPOINT": "http://localhost:9000", "API_MEMORY_LIMIT": "3g",
               "PROPERTY_PHOTOS_TOTAL_GB": "5", "PROPERTIES_ENABLED": "true", "DEVELOPMENTS_ENABLED": "true",
               "RENTAL_MONTHS_ENABLED": "true"}
    panel = os.path.join(os.path.dirname(sys.argv[1]), "panel.env")
    with open(panel, "w", encoding="utf-8") as file:
        file.writelines(f"{name}={value}\n" for name, value in values.items())
    subprocess.run(["docker", "compose", "--env-file", panel, "-f", f"{ROOT}/deploy/compose.prod.yml",
                    "-f", f"{ROOT}/.github/workflows/measure_everything.compose.yml", "up", "-d", "--no-build",
                    "--wait", "--quiet-pull", "imobflix-caddy", "mailpit"], check=True)


class Counts:
    """What each kind of request answered, in the part that is running."""

    def __init__(self):
        self.lock, self.done, self.failed = threading.Lock(), {}, {}

    def add(self, kind, why=None):
        with self.lock:
            into, name = (self.failed, f"{kind}: {why}") if why else (self.done, kind)
            into[name] = into.get(name, 0) + 1


counts = Counts()


class Person:
    """A broker with their own account and address."""

    def __init__(self, number):
        self.cookies, self.workspace = {}, None
        self.address = f"198.51.100.{number + 1}"
        mark = random.randrange(10**7, 10**8)
        self.email, self.password, phone = f"ana.{mark}@example.com", f"Senha-longa-{mark}!", f"119{mark}"
        self.ok("POST", "/sign-ups", {"name": "Ana Inventada", "email": self.email, "phone": phone, "terms": True,
                                      "password": self.password, "terms_version": self.ok("GET", "/terms")["version"]})
        self.ok("POST", "/sign-ups/current/email/confirm", {"code": code_sent(self.email)})
        self.ok("POST", "/sign-ups/current/phone/confirm", {"code": code_sent(f"55{phone}@whatsapp.localhost")})
        self.ok("POST", "/workspaces", {"name": f"Conta {mark}", "document_type": "cpf", "document": new_cpf()})
        self.sign_in()
        # A customer takes 50 files.
        self.customers = itertools.cycle([
            self.ok("POST", "/contacts", {"name": f"Lia Inventada {place}", "whatsapp": f"629{mark + place}"})["id"]
            for place in range(5)])
        house = self.ok("POST", "/properties", {"action_id": key(), "purpose": "sale", "category": "house",
                                                "state": "GO", "city": "Goiânia", "district": "Setor Bueno"})
        self.photos = f"/properties/{house['id']}/photos"
        tower = self.ok("POST", "/developments", {"action_id": key(), "name": f"Torre Inventada {mark}", "category": "apartment",
                                                  "developer_name": "Construtora Exemplo", "state": "GO", "city": "Goiânia",
                                                  "district": "Setor Bueno"})
        # A floor plan takes 5 drawings.
        plans = f"/developments/{tower['id']}/floor-plans"
        self.drawings = [
            f"{plans}/{self.ok('POST', plans, {'action_id': key(), 'floor_plan': plan})['id']}/photos"
            for plan in ({"name": f"Planta {place}", "category": "apartment", "private_area": "65.5", "bedrooms": 2,
                          "availability": "available"} for place in range(PLANS))]
        self.next_drawing = itertools.cycle(self.drawings)
        self.book = self.ok("POST", "/finance/books", {"action_id": key(), "name": "Empresa", "kind": "business"})["id"]
        self.account = self.ok("POST", f"/finance/books/{self.book}/accounts", {"name": "Conta Exemplo"})["id"]
        # Two images of 10 MB, which a copy of the own data carries.
        for path in ("/profile/photo", "/profile/creci-card"):
            self.ok("PUT", path, raw=b"\xff\xd8\xff\xe0" + random.randbytes(10 * MB - 4))

    def headers(self, method):
        sent = {"Origin": SITE, "X-Forwarded-For": self.address,
                "Cookie": "; ".join(f"{name}={value}" for name, value in list(self.cookies.items()))}
        if method != "GET" and self.workspace:
            sent["X-Workspace-Id"] = self.workspace
        return sent

    def call(self, method, path, body=None, raw=None, before_the_end=None, headers=None):
        """`before_the_end` waits with the whole body sent, except its last piece."""
        sent = {**self.headers(method), **(headers or {})}
        if body is not None:
            raw, sent["Content-Type"] = json.dumps(body).encode(), "application/json"
        elif raw is not None:
            sent["Content-Type"] = "application/octet-stream"
        connection = http.client.HTTPConnection("127.0.0.1", 3400, timeout=170)
        try:
            if before_the_end:
                connection.request(method, f"/api{path}", None, {**sent, "Content-Length": str(len(raw))})
                connection.send(memoryview(raw)[:-65_536])
                before_the_end()
                connection.send(memoryview(raw)[-65_536:])
            else:
                connection.request(method, f"/api{path}", raw, sent)
            response = connection.getresponse()
            content = response.read()
            for cookie in response.headers.get_all("Set-Cookie") or []:
                name, value = cookie.split(";")[0].split("=", 1)
                self.cookies.pop(name, None)
                if value:
                    self.cookies[name] = value
            return response.status, content
        finally:
            connection.close()

    def ok(self, method, path, body=None, raw=None):
        status, content = self.call(method, path, body, raw)
        if status >= 300:
            sys.exit(f"{method} {path}: {status} {content[:500]}")
        return json.loads(content).get("data") if content else None

    def counted(self, kind, *args, **options):
        try:
            status, content = self.call(*args, **options)
        except Exception as error:
            return counts.add(kind, type(error).__name__)
        return counts.add(kind, None if status < 300 else f"{status} {content[:160].decode(errors='replace')}")

    def sign_in(self):
        self.cookies.clear()
        self.workspace = None
        self.ok("POST", "/sign-in", {"email": self.email, "password": self.password})
        self.workspace = self.ok("GET", "/me")["workspace"]["id"]

    def send_file(self, kind, wait=None):
        if kind in ("photo", "drawing"):
            # A comment inside the JPG makes each copy another photo.
            raw = PHOTO[:2] + b"\xff\xfe\x00\x12" + random.randbytes(16) + PHOTO[2:]
            images = self.photos if kind == "photo" else next(self.next_drawing)
            path, headers = f"{images}?action_id={key()}&batch_id={key()}&place=1", {}
        elif kind == "statement":
            raw, headers = STATEMENT, {}
            path = f"/finance/books/{self.book}/statement-imports?account={self.account}"
        else:
            raw, headers = FILE, {"X-File-Name": "contrato.pdf"}
            path = f"/contact-documents?kind=identity&contact_id={next(self.customers)}"
        self.counted(kind, "POST", path, raw=raw, before_the_end=wait, headers=headers)

    def download_copy(self, opened, release):
        """Holds the file open in the API until `release`."""
        connection = http.client.HTTPConnection("127.0.0.1", 3400, timeout=170)
        try:
            body = json.dumps({"current_password": self.password})
            connection.request("POST", "/api/me/data-copy", body, {**self.headers("POST"), "Content-Type": "application/json"})
            response = connection.getresponse()
            wait_for(opened)
            release.wait(120)
            content = response.read()
            is_whole = response.status == 200 and len(content) > 20 * MB
            counts.add("copy", None if is_whole else f"{response.status} {len(content)} bytes {content[:160]}")
        except Exception as error:
            counts.add("copy", type(error).__name__)
        finally:
            connection.close()


def wait_for(barrier):
    try:
        barrier.wait(60)
    except threading.BrokenBarrierError:
        counts.add("together", "not everybody arrived within 60 seconds")


def key():
    return str(uuid.uuid4())


def new_cpf():
    digits = [1, *(random.randrange(10) for _ in range(7)), 2]
    for length in (9, 10):
        total = sum(digit * (length + 1 - place) for place, digit in enumerate(digits[:length]))
        digits.append(total * 10 % 11 % 10)
    return "".join(map(str, digits))


def mail(path):
    connection = http.client.HTTPConnection("127.0.0.1", 8025, timeout=30)
    connection.request("GET", f"/api/v1{path}")
    answer = json.loads(connection.getresponse().read())
    connection.close()
    return answer


def code_sent(to):
    query = urllib.parse.urlencode({"query": f'to:"{to}"'})
    for _ in range(60):
        for message in mail(f"/search?{query}")["messages"]:
            if code := re.search(r"\b\d{6}\b", mail(f"/message/{message['ID']}")["Text"]):
                return code[0]
        time.sleep(0.5)
    sys.exit(f"no code arrived to {to}")


def statement():
    """5,000 lines and almost 5 MB: the most that is accepted."""
    lines = "".join(f"<STMTTRN><DTPOSTED>202611{1 + n % 28:02}<TRNAMT>-{n + 1}.00<FITID>N{n}<NAME>{'Compra ' * 28}{n}"
                    f"<MEMO>{'Pagamento de exemplo ' * 35}{n}</STMTTRN>" for n in range(5_000))
    return f"OFXHEADER:100\r\n\r\n<OFX><STMTRS>{lines}</STMTRS></OFX>".encode()


STATEMENT = statement()
assert 4.5 * MB < len(STATEMENT) <= 5 * MB, len(STATEMENT)


def send_together(kinds):
    """As many uploads as the API takes at once, all in its memory before the first one ends."""
    everybody = threading.Barrier(len(kinds))
    with ThreadPoolExecutor(len(kinds)) as pool:
        for place, kind in enumerate(kinds):
            pool.submit(people[place % UPLOADERS].send_file, kind, lambda: wait_for(everybody))


def open_copies(release):
    """The most copies of the own data that the API keeps open."""
    # Not the rows of who is entering meanwhile: each one locks three, and this would lock them in another order.
    psql("DELETE FROM auth.rate_limits WHERE scope NOT LIKE 'failed_sign_ins%'")
    opened = threading.Barrier(PEOPLE + 1)
    pool = ThreadPoolExecutor(PEOPLE)
    for person in people:
        pool.submit(person.download_copy, opened, release)
    return pool, opened


def photos_now():
    found = [photo["status"] for person in people for images in (person.photos, *person.drawings)
             for photo in person.ok("GET", images)]
    if "failed" in found:
        counts.add("prepared photo", "failed")
    return len(found), found.count("ready")


def queue_photos():
    """Never empty: each property takes 40 photos, so they go to those who send nothing else. Half are drawings."""
    sent, ready = photos_now()
    for _ in range(12 - (sent - ready)):
        next(owners_of_photos).send_file(next(kinds_of_photo))


def drawings_ready():
    """How many, and the least and the most MB that the versions of one take."""
    many, *sizes = psql("SELECT count(*), round(min(versions_bytes) / 1048576.0, 1), round(max(versions_bytes) / 1048576.0, 1) "
                        "FROM properties.photos WHERE floor_plan_id IS NOT NULL AND status = 'ready'").split("|")
    return int(many), sizes


def previews():
    """What the readers read: the whole statement of each person."""
    psql("DELETE FROM finance.statement_imports")
    for person in people:
        address = f"/finance/books/{person.book}/statement-imports"
        person.preview = f"{address}/{person.ok('POST', f'{address}?account={person.account}', raw=STATEMENT)['import']['id']}"


def keep_doing(stop, act, times):
    def repeat():
        while not stop.is_set():
            act()
    threads = [threading.Thread(target=repeat, daemon=True) for _ in range(times)]
    for thread in threads:
        thread.start()
    return threads


def read_something():
    person = random.choice(people)
    person.counted("read", "GET", random.choice([person.preview, person.preview, person.photos,
                                                f"/finance/books/{person.book}/entries?year=2026&per_page=100"]))


def check_password():
    # The answer has new cookies, which this must not mix with those of who is working.
    other = Person.__new__(Person)
    other.cookies, other.workspace, other.address = {}, None, "198.51.100.200"
    person = random.choice(people)
    other.counted("password", "POST", "/sign-in", {"email": person.email, "password": person.password})


def everything():
    """Until the peak is steady: files, statements, photos, copies, passwords and pages, all at once."""
    stop, started, pid = threading.Event(), time.monotonic(), process()
    threads = keep_doing(stop, read_something, READERS) + keep_doing(stop, check_password, 4)
    with_photos = ["file", "file", "photo", "file", "file"] * 2
    kinds = [with_photos, ["file"] * UPLOADS, ["statement"] * UPLOADS, ["file", "statement"] * UPLOADERS]
    while True:
        turn = len(turns)
        queue_photos()
        release = threading.Event()
        pool, opened = open_copies(release)
        if turn % 8 < 4:
            # The copies are ready and held, and the uploads fill the memory meanwhile.
            wait_for(opened)
            send_together(kinds[turn % 4])
            release.set()
        else:
            # The copies are made while the uploads arrive and are kept.
            release.set()
            uploads = threading.Thread(target=send_together, args=(kinds[turn % 4],), daemon=True)
            uploads.start()
            wait_for(opened)
            uploads.join()
        pool.shutdown()
        if process() != pid:
            raise RuntimeError("the API stopped and started again")
        sent, ready = photos_now()
        turns.append((*peaks(), ready))
        seconds = time.monotonic() - started
        print(f"turn {turn + 1}, {seconds:.0f} s: {ready} photos prepared, {sent - ready} waiting, {turns[-1][:2]} MB, "
              f"{counts.failed or 'nothing failed'}", flush=True)
        before = [max(of[:2]) for of in turns[:-STEADY_TURNS]]
        if before and max(turns[-1][:2]) - before[-1] <= STEADY_MB and ready >= LEAST_PHOTOS \
                and drawings_ready()[0] >= LEAST_DRAWINGS:
            break
        if turn + 1 >= MOST_TURNS or seconds > MOST_SECONDS:
            counts.add("together", "the peak was still growing, or few photos were prepared")
            break
    notes.append(f"{ready} photos prepared in {seconds:.0f} s with everything: one every {seconds / max(ready, 1):.0f} s.")
    many, (least, most) = drawings_ready()
    notes.append(f"{many} of them were drawings of floor plans, whose versions take from {least} to {most} MB together.")
    stop.set()
    for thread in threads:
        thread.join()
    photos_alone()


def photos_alone():
    """With nothing else going on, whether the queue goes on by itself, and how fast."""
    sent, first = photos_now()
    more, started = min(4, sent - first), time.monotonic()
    while (ready := photos_now()[1]) < first + more:
        if time.monotonic() - started > 180:
            raise RuntimeError(f"the queue of photos is stuck: {ready - first} of {more} in 3 minutes, with nothing else")
        time.sleep(1)
    notes.append(f"{more} photos prepared in {time.monotonic() - started:.0f} s with nothing else going on.")


def process():
    return shell("docker", "inspect", "-f", "{{.State.Pid}}", container("imobflix-api"))


def peaks():
    """The most memory of the process, and of the container, which also counts what Docker can take back."""
    pid = process()
    with open(f"/proc/{pid}/status", encoding="utf-8") as file:
        of_the_process = int(re.search(r"VmHWM:\s+(\d+) kB", file.read())[1]) // 1024
    with open(f"/proc/{pid}/cgroup", encoding="utf-8") as file:
        group = file.read().strip().split("::", 1)[1]
    with open(f"/sys/fs/cgroup{group}/memory.peak", encoding="utf-8") as file:
        return of_the_process, int(file.read()) // MB


def start_again():
    api = container("imobflix-api")
    shell("docker", "restart", api)
    for _ in range(60):
        if shell("docker", "inspect", "-f", "{{.State.Health.Status}}", api) == "healthy":
            return
        time.sleep(1)
    sys.exit("the API did not start again")


def finish(problem=None):
    """Says what was measured and ends, whatever the threads are still doing."""
    if not finishing.acquire(blocking=False):
        return threading.Event().wait()
    peak = max((max(of[:2]) for of in turns), default=0)
    fits = 0 < peak + SMALL_REQUESTS_MB <= GOAL_MB
    failed = dict(counts.failed)
    verdict = "NOT CONCLUDED" if problem or failed else "It fits" if fits else "IT DOES NOT FIT"
    lines = ["| part | process, MB | container, MB | answered | refused or failed |", "|---|---|---|---|---|",
             *(f"| {name}, alone (run 51735696020) | {of_the_process} | {of_the_container} | - | - |"
               for name, of_the_process, of_the_container in ALONE)]
    if turns:
        lines.append(f"| Everything, {len(turns)} turns | {turns[-1][0]} | {turns[-1][1]} | {dict(counts.done)} | {failed or '-'} |")
        lines += ["", f"- Peak at the end of each turn, MB: {', '.join(str(max(of[:2])) for of in turns)}.",
                  f"- Everything together: {peak} MB, plus {SMALL_REQUESTS_MB} MB of the small requests that the limits allow: {peak + SMALL_REQUESTS_MB} MB.",
                  f"- The most that {LIMIT_MB} MB allows with 25% to spare: {GOAL_MB} MB. **{verdict}.**"]
    lines += [f"- {note}" for note in notes]
    if problem or failed:
        lines.append(f"- **THE PEAK MAY BE TOO LOW**: {problem or 'something was refused or failed'}")
    table = "\n".join(lines)
    print(table, flush=True)
    with open(sys.argv[2], "a", encoding="utf-8") as file:
        file.write(table + "\n")
    # Not sys.exit, which waits for every thread.
    os._exit(0 if fits and not problem and not failed else 1)


# Process and container, in MB.
ALONE = [("At rest", 37, 10), ("Photo", 657, 623), ("Files", 509, 514), ("Statements", 162, 131),
         ("Baixar meus dados", 327, 323), ("Passwords", 171, 140), ("Reading", 98, 71)]
finishing, turns, notes = threading.Lock(), [], []
deadline = threading.Timer(DEADLINE, finish, [f"it did not end in {DEADLINE // 60} minutes"])
deadline.daemon = True
deadline.start()
try:
    start_the_stack()
    limits = shell("docker", "inspect", "-f", "{{.HostConfig.Memory}} {{.HostConfig.MemorySwap}} {{.HostConfig.NanoCpus}}",
                   container("imobflix-api"))
    print("limits of the API:", limits, flush=True)
    assert limits == f"{LIMIT_MB * MB} {LIMIT_MB * MB} 2000000000", limits
    people = [Person(number) for number in range(PEOPLE)]
    owners_of_photos = itertools.cycle(people[UPLOADERS:])
    kinds_of_photo = itertools.cycle(["photo", "drawing"])
    previews()
    # The photos enter only after this: one that a restart stops waits 5 minutes to be tried again.
    start_again()
    counts = Counts()
    everything()
except BaseException as error:
    traceback.print_exc()
    finish(f"{type(error).__name__}: {error}")
finish()
