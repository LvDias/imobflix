"""Measures the memory of the API of deploy/compose.prod.yml: measure_everything.py <photo> <summary>, as root.

Each part starts the API again, so its peak is only its own. All the data is invented.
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
UPLOADS = UPLOADERS * 2
FILE = b"%PDF-1.7 " + random.randbytes(20 * MB - 9)
with open(sys.argv[1], "rb") as photo_file:
    PHOTO = photo_file.read()


def shell(*command):
    return subprocess.run(command, check=True, capture_output=True, text=True).stdout.strip()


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
        self.customer = self.ok("POST", "/contacts", {"name": "Lia Inventada", "whatsapp": f"629{mark}"})["id"]
        house = self.ok("POST", "/properties", {"action_id": key(), "purpose": "sale", "category": "house",
                                                "state": "GO", "city": "Goiânia", "district": "Setor Bueno"})
        self.photos = f"/properties/{house['id']}/photos"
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
        except (OSError, http.client.HTTPException) as error:
            return counts.add(kind, type(error).__name__)
        return counts.add(kind, None if status < 300 else f"{status} {content[:160].decode(errors='replace')}")

    def sign_in(self):
        self.cookies.clear()
        self.workspace = None
        self.ok("POST", "/sign-in", {"email": self.email, "password": self.password})
        self.workspace = self.ok("GET", "/me")["workspace"]["id"]

    def send_file(self, kind, wait=None):
        if kind == "photo":
            # A comment inside the JPG makes each copy another photo.
            raw = PHOTO[:2] + b"\xff\xfe\x00\x12" + random.randbytes(16) + PHOTO[2:]
            path, headers = f"{self.photos}?action_id={key()}&batch_id={key()}&place=1", {}
        elif kind == "statement":
            raw, headers = STATEMENT, {}
            path = f"/finance/books/{self.book}/statement-imports?account={self.account}"
        else:
            raw, headers = FILE, {"X-File-Name": "contrato.pdf"}
            path = f"/contact-documents?kind=identity&contact_id={self.customer}"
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
        except (OSError, http.client.HTTPException) as error:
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
    psql("DELETE FROM auth.rate_limits")
    opened = threading.Barrier(PEOPLE + 1)
    pool = ThreadPoolExecutor(PEOPLE)
    for person in people:
        pool.submit(person.download_copy, opened, release)
    return pool, opened


def photos_now():
    found = [photo["status"] for person in people for photo in person.ok("GET", person.photos)]
    if "failed" in found:
        counts.add("prepared photo", "failed")
    return len(found), found.count("ready")


def queue_photos():
    """Never empty: each property takes 40 photos, so they go to those who send nothing else."""
    sent, ready = photos_now()
    for _ in range(12 - (sent - ready)):
        next(owners_of_photos).send_file("photo")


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
    threads = [threading.Thread(target=repeat) for _ in range(times)]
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


def for_a_while(act, times):
    stop = threading.Event()
    threads = keep_doing(stop, act, times)
    time.sleep(30)
    stop.set()
    for thread in threads:
        thread.join()


def wait_for_photos():
    for _ in range(600):
        sent, ready = photos_now()
        if sent == ready:
            return
        time.sleep(1)
    sys.exit("the photos were not prepared in 10 minutes")


def files():
    for _ in range(4):
        send_together(["file"] * UPLOADS)


def statements():
    for _ in range(4):
        send_together(["statement"] * UPLOADS)


def copies():
    for _ in range(3):
        release = threading.Event()
        pool, opened = open_copies(release)
        wait_for(opened)
        time.sleep(3)
        release.set()
        pool.shutdown()


def everything():
    stop = threading.Event()
    threads = keep_doing(stop, read_something, READERS) + keep_doing(stop, check_password, 4)
    before = photos_now()[1]
    with_photos = ["file", "file", "photo", "file", "file"] * 2
    kinds = [with_photos, ["file"] * UPLOADS, ["statement"] * UPLOADS, ["file", "statement"] * UPLOADERS]
    for turn in range(8):
        queue_photos()
        release = threading.Event()
        pool, opened = open_copies(release)
        if turn < 4:
            # The copies are ready and held, and the uploads fill the memory meanwhile.
            wait_for(opened)
            send_together(kinds[turn % 4])
            release.set()
        else:
            # The copies are made while the uploads arrive and are kept.
            release.set()
            uploads = threading.Thread(target=send_together, args=(kinds[turn % 4],))
            uploads.start()
            wait_for(opened)
            uploads.join()
        pool.shutdown()
        sent, ready = photos_now()
        print(f"turn {turn + 1}: {ready - before} photos prepared, {sent - ready} waiting, {peaks()} MB", flush=True)
        if sent == ready:
            counts.add("together", "no photo was being prepared at the end of a turn")
    stop.set()
    for thread in threads:
        thread.join()
    wait_for_photos()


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


def measure(name, what, act, prepare=None):
    global counts
    psql("DELETE FROM auth.rate_limits")
    for person in people:
        person.sign_in()
    previews()
    counts = Counts()
    if prepare:
        prepare()
    start_again()
    started, pid = time.monotonic(), process()
    act()
    if process() != pid:
        counts.add("api", "it stopped and started again")
    result = (name, what, *peaks(), counts.done, counts.failed)
    print(f"{result} {time.monotonic() - started:.0f} s", flush=True)
    return result


start_the_stack()
api = container("imobflix-api")
limits = shell("docker", "inspect", "-f", "{{.HostConfig.Memory}} {{.HostConfig.MemorySwap}} {{.HostConfig.NanoCpus}}", api)
print("limits of the API:", limits)
assert limits == f"{LIMIT_MB * MB} {LIMIT_MB * MB} 2000000000", limits
people = [Person(number) for number in range(PEOPLE)]
owners_of_photos = itertools.cycle(people[UPLOADERS:])

results = [
    measure("At rest", "the routines of the start", lambda: time.sleep(20)),
    measure("Photo", "the worst one, one after the other", wait_for_photos, queue_photos),
    measure("Files", f"{UPLOADS} of 20 MB at once", files),
    measure("Statements", f"{UPLOADS} of 5 MB and 5,000 lines at once", statements),
    measure("Baixar meus dados", f"{PEOPLE} of 20 MB open at once", copies),
    measure("Passwords", "4 people entering without a pause", lambda: for_a_while(check_password, 4)),
    measure("Reading", f"{READERS} people, half of the pages with 5,000 lines", lambda: for_a_while(read_something, READERS)),
    measure("Everything", "all of the above at the same time", everything, queue_photos),
]

lines = ["| part | what | process, MB | container, MB | answered | refused or failed |", "|---|---|---|---|---|---|"]
for name, what, of_the_process, of_the_container, done, failed in results:
    lines.append(f"| {name} | {what} | {of_the_process} | {of_the_container} | {done or '-'} | {failed or '-'} |")
rest, *parts, together = [result[2] for result in results]
total = rest + sum(part - rest for part in parts)
peak = max(results[-1][2:4])
fits = peak + SMALL_REQUESTS_MB <= GOAL_MB
lines += ["", f"- Sum of the parts, from the process: {total} MB. Files and statements share the same {UPLOADS} places, so it counts too much.",
          f"- Everything together: {peak} MB, plus {SMALL_REQUESTS_MB} MB of the small requests that the limits allow: {peak + SMALL_REQUESTS_MB} MB.",
          f"- The most that 3 GB allows with 25% to spare: {GOAL_MB} MB. **{'It fits' if fits else 'IT DOES NOT FIT'}.**"]
table = "\n".join(lines)
print(table)
with open(sys.argv[2], "a", encoding="utf-8") as file:
    file.write(table + "\n")
if any(result[5] for result in results):
    sys.exit("something was refused or failed: the peak may be too low")
sys.exit(None if fits else "3 GB is not enough")
