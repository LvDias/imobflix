"""Many people at the same time, each in an invented account of three years: measure_many_people.py <photo> <summary>, as root.

The stack is deploy/compose.prod.yml, asked through Caddy. Slow or refused never fails the job: it is what is measured.
Not measured: the browser, the site, the internet, people of the same account, and the other projects of the real server.
"""
import http.client, json, os, pathlib, random, re, resource, secrets, subprocess, sys, threading, time, traceback, urllib.parse, uuid
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timedelta, timezone

BORN = time.monotonic()
# Every person keeps up to 20 connections open, and the usual limit is 1,024 files.
resource.setrlimit(resource.RLIMIT_NOFILE, (65536, 65536))
HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
SITE, MB, SLOW, CORES = "http://localhost:3400", 1024 * 1024, 1.0, os.cpu_count()
PHOTO = pathlib.Path(sys.argv[1]).read_bytes()
# People, the pause between two pages in seconds, how long. The last one is not of people: it looks for what ends first.
STAGES = [(10, (2, 6), 80), (30, (2, 6), 80), (60, (2, 6), 80), (60, (0, 0.2), 50)]
# The table is written before the job is stopped.
DEADLINE, SETTLE = 12.5 * 60, 10


def shell(*command, **options):
    done = subprocess.run(command, capture_output=True, text=True, timeout=400, **options)
    if done.returncode:
        raise RuntimeError(f"{command[:3]}: {done.returncode} {done.stderr.strip()[-900:]}")
    return done.stdout.strip()


def container(service):
    return shell("docker", "ps", "-aq", "--filter", f"label=com.docker.compose.service={service}")


def psql(sql):
    return shell("docker", "exec", "-i", container("imobflix-postgres"), "psql", "-U", "imobflix", "-d", "imobflix",
                 "-v", "ON_ERROR_STOP=1", "-At", input=sql)


def start_the_stack():
    prod = f"{ROOT}/deploy/compose.prod.yml"
    required = set(re.findall(r"\$\{(\w+):\?\}", pathlib.Path(prod).read_text()))
    values = {name: secrets.token_hex(32 if name.startswith("AUTH_") else 16) for name in required}
    values |= {name: secrets.token_hex(8) for name in required if name.endswith("ACCESS_KEY")}
    values |= {name: "operation@example.com" for name in required if name.endswith("EMAIL") or name == "EMAIL_FROM"}
    # The memory is the one that deploy.md asks for before the photos of properties are turned on.
    values |= {"WEB_URL": SITE, "S3_PUBLIC_ENDPOINT": "http://localhost:9000", "API_MEMORY_LIMIT": "3g",
               "PROPERTY_PHOTOS_TOTAL_GB": "5", "PROPERTIES_ENABLED": "true", "DEVELOPMENTS_ENABLED": "true",
               "RENTAL_MONTHS_ENABLED": "true"}
    panel = pathlib.Path(sys.argv[1]).with_name("panel.env")
    panel.write_text("".join(f"{name}={value}\n" for name, value in values.items()))
    subprocess.run(["docker", "compose", "--env-file", panel, "-f", prod, "-f", HERE / "measure_many_people.compose.yml",
                    "up", "-d", "--no-build", "--wait", "--quiet-pull", "imobflix-caddy", "mailpit"], check=True)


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
    raise RuntimeError(f"no code arrived to {to}")


class Results:
    """Of one stage. What starts while it settles is not counted."""

    def __init__(self):
        self.lock, self.pages, self.writes, self.answers, self.requests = threading.Lock(), {}, {}, {}, 0
        self.counts_from = time.monotonic() + SETTLE

    def add(self, into, name, started, whys):
        if started < self.counts_from:
            return
        with self.lock:
            into.setdefault(name, []).append((time.monotonic() - started, any(whys)))
            self.requests += len(whys)
            for why in filter(None, whys):
                self.answers[why] = self.answers.get(why, 0) + 1


class Person:
    """With their own account, address and connections."""

    def __init__(self, number):
        self.cookies, self.workspace, self.own = {}, None, threading.local()
        self.address = f"198.51.100.{number + 1}"
        # As a page does: all its requests at once.
        self.browser = ThreadPoolExecutor(20)
        mark = f"{number:02}{random.randrange(10**5, 10**6)}"
        email, phone = f"ana.{mark}@example.com", f"119{mark}"
        self.ok("POST", "/sign-ups", {"name": "Ana Inventada", "email": email, "phone": phone, "terms": True,
                                      "password": f"Senha-longa-{mark}!", "terms_version": self.ok("GET", "/terms")["version"]})
        self.ok("POST", "/sign-ups/current/email/confirm", {"code": code_sent(email)})
        self.ok("POST", "/sign-ups/current/phone/confirm", {"code": code_sent(f"55{phone}@whatsapp.localhost")})
        self.ok("POST", "/workspaces", {"name": f"Conta {mark}", "document_type": "cpf", "document": new_cpf()})
        self.workspace = self.ok("GET", "/me")["workspace"]["id"]
        self.book = self.ok("POST", "/finance/books", {"action_id": key(), "name": "Empresa", "kind": "business"})["id"]
        self.account = self.ok("POST", f"/finance/books/{self.book}/accounts", {"name": "Conta inventada"})["id"]
        self.ok("GET", "/stages")  # the first reading creates them

    def fill(self):
        """The account of three years of measure_daily_reads, with photos that take no space of the limit."""
        member, user = psql(f"SELECT id, user_id FROM auth.members WHERE workspace_id = '{self.workspace}';").split("|")
        sql = (HERE / "measure_many_people.sql").read_text().split("-- What autovacuum does")[0]
        assert sql.count("3000000, 1500000") == 1
        sql = sql.replace("3000000, 1500000", "300, 150")
        for name, value in (("workspace", self.workspace), ("book", self.book), ("account", self.account), ("member", member),
                            ("user", user)):
            sql = sql.replace(f"@{name}@", value)
        psql(sql)
        self.member = member
        where = f"FROM customers.contacts WHERE workspace_id = '{self.workspace}'"
        self.full = psql(f"SELECT id {where} AND name = 'Cliente Inventado 1';")
        self.contacts = psql(f"SELECT id {where} LIMIT 50;").split()
        self.houses = psql(f"SELECT id FROM properties.properties WHERE workspace_id = '{self.workspace}' LIMIT 20;").split()
        self.category = psql(f"SELECT id FROM finance.categories WHERE book_id = '{self.book}' AND entry_group = 'expense' LIMIT 1;")
        self.pages = pages_of(self)

    def call(self, method, path, body=None, raw=None):
        headers = {"Origin": SITE, "X-Forwarded-For": self.address,
                   "Cookie": "; ".join(f"{name}={value}" for name, value in list(self.cookies.items()))}
        if self.workspace:
            headers["X-Workspace-Id"] = self.workspace
        if body is not None:
            raw, headers["Content-Type"] = json.dumps(body).encode(), "application/json"
        elif raw is not None:
            headers["Content-Type"] = "application/octet-stream"
        if not hasattr(self.own, "caddy"):
            self.own.caddy = http.client.HTTPConnection("127.0.0.1", 3400, timeout=60)
        try:
            self.own.caddy.request(method, f"/api{path}", raw, headers)
            response = self.own.caddy.getresponse()
            content = response.read()
        except Exception:
            self.own.caddy.close()
            del self.own.caddy
            raise
        for cookie in response.headers.get_all("Set-Cookie") or []:
            name, value = cookie.split(";")[0].split("=", 1)
            self.cookies[name] = value
        return response.status, content

    def ok(self, *args, **options):
        status, content = self.call(*args, **options)
        if status >= 300:
            raise RuntimeError(f"{args[:2]}: {status} {content[:400]}")
        return json.loads(content).get("data") if content else None

    def why(self, *args, **options):
        """Nothing when it was answered, or what the person would read."""
        try:
            status, content = self.call(*args, **options)
        except Exception as error:
            return f"no answer: {type(error).__name__}"
        if status < 300:
            return None
        try:
            return f"{status} {json.loads(content)['error']['message']}"
        except (ValueError, KeyError, TypeError):
            return f"{status} without a message of the API"

    def open_page(self, results, page):
        started = time.monotonic()
        results.add(results.pages, page, started, list(self.browser.map(lambda path: self.why("GET", path), self.pages[page])))

    def write(self, results):
        kind = random.choices(["follow-up", "entry", "deal", "photo"], [4, 3, 2, 1])[0]
        day = f"{datetime.now(timezone.utc) + timedelta(days=3):%Y-%m-%d}"
        if kind == "follow-up":
            sent = ("/follow-ups", {"action_id": key(), "action": "Ligar", "contact_id": random.choice(self.contacts), "due_on": day,
                    "assignee_id": self.member})
        elif kind == "entry":
            sent = (f"/finance/books/{self.book}/entries", {"action_id": key(), "amount": 12345, "account": self.account,
                    "category": self.category, "date": "2026-12-01", "description": "Gasto inventado", "frequency": "once",
                    "payment_method": "pix", "status": "settled"})
        elif kind == "deal":
            sent = ("/deals", {"action_id": key(), "contact_id": random.choice(self.contacts), "property_title": "Casa inventada",
                               "value_cents": 50000000})
        else:
            # A comment inside the JPG makes each copy another photo.
            raw = PHOTO[:2] + b"\xff\xfe\x00\x12" + random.randbytes(16) + PHOTO[2:]
            sent = (f"/properties/{random.choice(self.houses)}/photos?action_id={key()}&batch_id={key()}&place=1", None, raw)
        started = time.monotonic()
        results.add(results.writes, kind, started, [self.why("POST", *sent)])

    def import_statement(self, results, mark):
        imports = f"/finance/books/{self.book}/statement-imports"
        lines = "".join(f"<STMTTRN><DTPOSTED>202611{1 + n % 28:02}<TRNAMT>-{n + 1}.37<FITID>{mark}N{n}<NAME>Compra inventada {n}</STMTTRN>"
                        for n in range(500))
        raw = f"OFXHEADER:100\r\n\r\n<OFX><STMTRS>{lines}</STMTRS></OFX>".encode()
        started = time.monotonic()
        try:
            preview = self.ok("POST", f"{imports}?account={self.account}", raw=raw)["import"]
        except Exception as error:
            return results.add(results.writes, "statement, 500 lines read", started, [str(error)[:200]])
        results.add(results.writes, "statement, 500 lines read", started, [None])
        chosen = [{"number": line["number"], "category": self.category, "situation": line["situation"]} for line in preview["lines"]]
        started = time.monotonic()
        why = self.why("POST", f"{imports}/{preview['id']}/confirmation", {"lines": chosen})
        results.add(results.writes, "statement, 500 lines saved", started, [why])

    def work(self, results, pause, until):
        time.sleep(random.uniform(0, max(pause[1], 1)))
        self.open_page(results, "Início")
        while time.monotonic() < until:
            time.sleep(random.uniform(*pause))
            self.open_page(results, random.choice(list(self.pages)))
            if random.random() < 0.25:
                self.write(results)


def pages_of(person):
    # As measure_daily_reads: what each screen asks when it opens.
    today = datetime.now(timezone(timedelta(hours=-3)))
    before = today.replace(day=1) - timedelta(days=1)
    in_book, full = f"/finance/books/{person.book}", person.full
    month, of_months = f"year={before.year}&month={before.month}", "/properties/rental-months"
    return {
        "Início": ["/me", "/finance/books", "/finance/charge-notices?per_page=5", "/finance/commissions?view=to_review&per_page=1",
            "/terms", "/follow-ups?when=until_today&assignee=me&page=1&per_page=100", "/contacts/birthdays?page=1&per_page=100",
            "/deals?stopped=true&sort=longest_stopped&page=1&per_page=5", "/stages", "/contacts?per_page=1",
            "/properties/authorization-notices?page=1&per_page=5", "/properties/rental-notices?page=1&per_page=5",
            "/properties/rental-month-notices?kind=late&per_page=5", "/properties/rental-month-notices?kind=transfer&per_page=5",
            "/developments/price-list-notices?page=1&per_page=5", "/properties?arrival=pending&page=1&per_page=1",
            "/properties?status=all&page=1&per_page=1", "/profile"],
        "Clientes": ["/contacts?page=1&per_page=20", "/labels"],
        "Clientes, busca": ["/contacts?text=inventado%2029&page=1&per_page=20"],
        "Ficha de um cliente cheio": [f"/contacts/{full}", f"/contacts/{full}/timeline?page=1", f"/contacts/{full}/consents?page=1",
            f"/deals?contact_id={full}&page=1&per_page=10", f"/follow-ups?contact_id={full}&page=1", f"/contact-documents?contact_id={full}",
            f"/properties/of-owner/{full}?page=1", f"/properties/rentals-of/{full}?page=1", "/stages", "/members?page=1&per_page=100"],
        "Quadro": ["/deals/board", "/stages", "/members?page=1&per_page=100", "/labels"],
        "Lançamentos do mês": [f"{in_book}/entries?{month}&page=1&per_page=20", f"{in_book}/catalog"],
        "Resumo": [f"{in_book}/summary?{month}", f"{in_book}/cash-flow?year={before.year}"],
        "Imóveis": ["/properties?page=1&per_page=20", "/properties/places", "/properties/removed?page=1&per_page=1"],
        "Aluguéis do mês": [f"{of_months}?due_month={today:%Y-%m}&filter=all&page=1&per_page=20", f"{of_months}/summary?due_month={today:%Y-%m}"],
    }


class Machine:
    """What is in use, twice a second: connections, processor and memory."""

    def __init__(self):
        self.groups, self.pids = {}, {}
        for service in ("imobflix-api", "imobflix-postgres", "imobflix-caddy"):
            pid = self.pids[service] = shell("docker", "inspect", "-f", "{{.State.Pid}}", container(service))
            group = pathlib.Path(f"/proc/{pid}/cgroup").read_text().strip().split("::", 1)[1]
            self.groups[service] = pathlib.Path(f"/sys/fs/cgroup{group}")
        self.connections, self.memory = [], []
        # One session for the whole measure. `idle` is a connection that waits in the pool; all the others are taken by a request.
        self.watcher = subprocess.Popen(["docker", "exec", "-i", container("imobflix-postgres"), "psql", "-U", "imobflix", "-d",
            "imobflix", "-At"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        self.watcher.stdin.write("SELECT count(*), count(*) FILTER (WHERE state <> 'idle'), count(*) FILTER (WHERE wait_event_type = "
            "'Lock') FROM pg_stat_activity WHERE usename = 'imobflix_app' \\watch 0.5\n")
        self.watcher.stdin.flush()
        threading.Thread(target=self.read_connections, daemon=True).start()
        threading.Thread(target=self.read_memory, daemon=True).start()

    def read_connections(self):
        for line in self.watcher.stdout:
            if found := re.fullmatch(r"(\d+)\|(\d+)\|(\d+)", line.strip()):
                self.connections.append((time.monotonic(), *map(int, found.groups())))

    def read_memory(self):
        while True:
            try:
                status = pathlib.Path(f"/proc/{self.pids['imobflix-api']}/status").read_text()
                self.memory.append((time.monotonic(), int(re.search(r"VmRSS:\s+(\d+)", status)[1]) // 1024))
            except OSError:
                pass  # the API stopped: the state of the container says so at the end
            time.sleep(0.5)

    def processor(self):
        used = {service: int(re.search(r"usage_usec (\d+)", (group / "cpu.stat").read_text())[1]) / 1e6
                for service, group in self.groups.items()}
        held = int(re.search(r"throttled_usec (\d+)", (self.groups["imobflix-api"] / "cpu.stat").read_text())[1]) / 1e6
        whole = [int(value) for value in pathlib.Path("/proc/stat").read_text().split("\n")[0].split()[1:9]]
        return {**used, "held": held, "idle": (whole[3] + whole[4]) / os.sysconf("SC_CLK_TCK"), "asking": sum(os.times()[:2]),
                "at": time.monotonic()}


def share(times, part):
    return sorted(times)[min(len(times) - 1, int(len(times) * part))]


def table_of(name, results, before, after, machine, pool_waits):
    seconds = after["at"] - before["at"]
    cores = {what: (after[what] - before[what]) / seconds for what in after if what != "at"}
    samples = [sample[1:] for sample in machine.connections if before["at"] <= sample[0] <= after["at"]]
    memory = [used for at, used in machine.memory if before["at"] <= at <= after["at"]]
    text = f"\n### {name}\n\n{results.requests} requests in {seconds:.0f} s, {results.requests / seconds:.0f} a second.\n\n"
    text += "| page or save | times | median, ms | 95% within, ms | worst, ms | over 1 s | with a failure |\n|---|---|---|---|---|---|---|\n"
    for what, runs in [*results.pages.items(), *sorted(results.writes.items())]:
        times = [seconds_of for seconds_of, _ in runs]
        text += (f"| {what} | {len(runs)} | {share(times, 0.5) * 1000:.0f} | {share(times, 0.95) * 1000:.0f} | {max(times) * 1000:.0f} | "
                 f"{sum(one > SLOW for one in times)} | {sum(failed for _, failed in runs)} |\n")
    if samples:
        most = max(total for total, _, _ in samples)
        full = sum(busy >= 10 for _, busy, _ in samples)
        text += (f"\n- Connections of the API: {most} open at most, of 10. All 10 in use in {100 * full / len(samples):.0f}% of "
                 f"{len(samples)} looks; {sum(busy for _, busy, _ in samples) / len(samples):.1f} on average. "
                 f"Waiting for a lock: {max(waiting for _, _, waiting in samples)} at most.\n")
    text += f"- Requests that waited over 2 s for a connection, or gave up after 30 s: {pool_waits}.\n"
    text += (f"- Processor, in cores: API {cores['imobflix-api']:.2f} of 2 (held back by its limit {cores['held']:.2f} s a second, "
             f"summed over its threads), Postgres {cores['imobflix-postgres']:.2f}, Caddy {cores['imobflix-caddy']:.2f}, who asks "
             f"{cores['asking']:.2f}, idle {cores['idle']:.2f} of {CORES}.\n")
    if memory:
        text += f"- Memory of the API: {max(memory)} MB at most, of 3072.\n"
    text += "".join(f"- {many} x {why}\n" for why, many in sorted(results.answers.items(), key=lambda one: -one[1])[:12])
    return text


def run_stage(people, machine, number, pause, seconds, name):
    results, since = Results(), time.time()
    until = time.monotonic() + SETTLE + seconds
    threads = [threading.Thread(target=person.work, args=(results, pause, until), daemon=True) for person in people[:number]]
    for thread in threads:
        thread.start()
    time.sleep(SETTLE)
    before = machine.processor()
    # In the middle, somebody imports a statement.
    time.sleep(seconds / 2)
    importing = threading.Thread(target=people[0].import_statement, args=(results, f"S{len(report)}"), daemon=True)
    importing.start()
    time.sleep(max(0, until - time.monotonic()))
    after = machine.processor()
    for thread in [*threads, importing]:
        thread.join(65)
    log = subprocess.run(["docker", "logs", "--since", f"{since:.0f}", container("imobflix-api")], capture_output=True, text=True)
    waits = len(re.findall(r"time to acquire exceeded|pool timed out", log.stdout + log.stderr))
    with results.lock:
        report.append(table_of(name, results, before, after, machine, waits))
    print(report[-1], flush=True)


def finish(problem=None):
    if not finishing.acquire(blocking=False):
        return threading.Event().wait()
    text = "\n".join(report) + (f"\n**STOPPED BEFORE THE END: {problem}**\n" if problem else "")
    try:
        text += "\nThe API at the end: " + shell("docker", "inspect", "-f", "{{.State.Status}}, started {{.State.StartedAt}}, killed for "
                                                  "memory: {{.State.OOMKilled}}, started again {{.RestartCount}} times", container("imobflix-api")) + "\n"
    except Exception as error:
        text += f"\nThe state of the API could not be read: {error}\n"
    if problem:
        print(problem, flush=True)
    with open(sys.argv[2], "a", encoding="utf-8") as file:
        file.write(text)
    print(text[text.rfind("\nThe "):], flush=True)
    # Without a table there is nothing to read, and only then it is red. Not sys.exit, which waits for every thread.
    os._exit(0 if report else 1)


def say(what):
    print(f"{time.monotonic() - BORN:.0f} s: {what}", flush=True)


report, finishing = [], threading.Lock()
timer = threading.Timer(DEADLINE, finish, ["out of time"])
timer.daemon = True
timer.start()
try:
    start_the_stack()
    say("the stack is up; max_connections of Postgres: " + psql("SHOW max_connections;"))
    with ThreadPoolExecutor(6) as pool:
        people = list(pool.map(Person, range(max(stage[0] for stage in STAGES))))
    say(f"{len(people)} accounts")
    with ThreadPoolExecutor(CORES) as pool:
        list(pool.map(Person.fill, people))
    psql("VACUUM (ANALYZE);")
    say("three years in each account; entries in the database: " + psql("SELECT count(*) FROM finance.entries;"))
    machine = Machine()
    for number, pause, seconds in STAGES:
        if time.monotonic() - BORN + SETTLE + seconds + 20 > DEADLINE:
            report.append(f"\n### {number} people, a pause of {pause[0]} to {pause[1]} s\n\nNot measured: there was no time left.\n")
            continue
        run_stage(people, machine, number, pause, seconds, f"{number} people, a pause of {pause[0]} to {pause[1]} s between pages")
        say("stage ended")
except BaseException as error:
    traceback.print_exc()
    finish(f"{type(error).__name__}: {error}")
finish()
