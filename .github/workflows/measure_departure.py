"""Times POST /member-departures/start in an agency filled in the database, while a colleague works. All the data is invented.

Any error ends the run at once, with the table of what was measured until then.
Not measured: the copy of the files for who left (DEPARTURE_PACKAGES_ENABLED off), which happens after the departure.
"""
import http.client, json, os, pathlib, random, re, subprocess, sys, threading, time

HERE = pathlib.Path(__file__).parent
DATABASE = ["docker", "exec", "-i", "imobflix-postgres", "psql", "-U", "imobflix", "-d", "imobflix", "-v", "ON_ERROR_STOP=1"]
LIMIT_S = 5.0
# As in ADR 0003, then the same with properties, then a common broker.
SIZES = [("No properties", 5000, 2000, 0, 3), ("With properties", 5000, 2000, 500, 4), ("Common", 500, 200, 50, 3)]
LEGAL = re.search(r'number:\s*"([^"]+)"', (HERE / "../../frontend/lib/legal.ts").read_text()).group(1)
HEAD = "| what | customers | deals | properties | run | request, s | locks, s | card of a colleague, worst s | customer of a colleague, worst s | " \
    f"writes | locks within {LIMIT_S:.0f} s |\n|---|---|---|---|---|---|---|---|---|---|---|\n"
rows = []


class Person:
    """One signed-in browser. Each thread uses its own."""

    def __init__(self, name):
        self.jar, self.account = {}, {}
        self.api = http.client.HTTPConnection("127.0.0.1", 8080, timeout=120)
        n = random.randrange(10**7, 10**8)
        self.name, self.email, self.password = f"{name} Exemplo {n}", f"{name.lower()}.{n}@example.com", f"Senha-longa-{n}!"
        phone = f"119{n}"
        self.call("POST", "/sign-ups", {"name": self.name, "email": self.email, "phone": phone, "password": self.password,
            "terms": True, "terms_version": LEGAL})
        self.call("POST", "/sign-ups/current/email/confirm", {"code": find(r"\b\d{6}\b", self.email)})
        self.call("POST", "/sign-ups/current/phone/confirm", {"code": find(r"\b\d{6}\b", f"55{phone}@whatsapp.localhost")})

    def call(self, method, path, body=None):
        headers = {"Origin": "http://localhost:3000", "Content-Type": "application/json", **self.account}
        if self.jar:
            headers["Cookie"] = "; ".join(f"{name}={value}" for name, value in self.jar.items())
        self.api.request(method, "/api" + path, None if body is None else json.dumps(body), headers)
        answer = self.api.getresponse()
        text = answer.read()
        for cookie in answer.headers.get_all("Set-Cookie") or []:
            name, value = cookie.split(";")[0].split("=", 1)
            self.jar[name] = value
        if answer.status >= 300:
            raise RuntimeError(f"{method} {path}: {answer.status} {text[:500]}")
        return json.loads(text).get("data") if text else None

    def enter(self):
        self.account["X-Workspace-Id"] = self.call("GET", "/me")["workspace"]["id"]


def find(pattern, to):
    """In the newest message to this address."""
    mail = http.client.HTTPConnection("127.0.0.1", 8025, timeout=60)
    for _ in range(60):
        mail.request("GET", "/api/v1/search?query=to%3A%22" + to.replace("@", "%40") + "%22")
        for message in json.loads(mail.getresponse().read())["messages"]:
            mail.request("GET", "/api/v1/message/" + message["ID"])
            if found := re.search(pattern, json.loads(mail.getresponse().read())["Text"]):
                return found.group(0)
        time.sleep(0.5)
    raise RuntimeError("no message to " + to)


def psql(sql):
    done = subprocess.run([*DATABASE, "-At"], input=sql, text=True, capture_output=True)
    if done.returncode:
        raise RuntimeError(done.stderr[:2000])
    return done.stdout.strip()


def cnpj():
    digits = [random.randrange(10) for _ in range(8)] + [0, 0, 0, 1]
    for size in (12, 13):
        rest = sum(digit * ((size - 1 - i) % 8 + 2) for i, digit in enumerate(digits)) % 11
        digits.append(0 if rest < 2 else 11 - rest)
    return "".join(map(str, digits))


def agency():
    psql("DELETE FROM auth.rate_limits;")
    owner = Person("Ana")
    owner.call("POST", "/workspaces", {"kind": "agency", "name": "Imobiliaria Inventada", "document_type": "cnpj", "document": cnpj()})
    owner.enter()
    brokers = []
    for name in ("Bruno", "Caio"):
        broker = Person(name)
        owner.call("POST", "/invitations", {"email": broker.email, "role": "broker"})
        opened = broker.call("POST", "/opened-invitation", {"token": find(r"#token=\S+", broker.email).removeprefix("#token=")})
        rule = opened["rule"]
        broker.call("POST", "/opened-invitation/accept",
            {"invitation_id": opened["id"], "rule": rule and {"accepted": True, **rule}})
        broker.enter()
        brokers.append(broker)
    return owner, *brokers


def fill(owner, leaver, colleague, customers, deals, properties):
    workspace = owner.account["X-Workspace-Id"]
    for _ in range(60):  # the stages come after the account, by an event
        if psql(f"SELECT count(*) FROM customers.stages WHERE workspace_id = '{workspace}';") != "0":
            break
        time.sleep(0.5)
    sql = (HERE / "measure_departure.sql").read_text()
    ids = {member["name"]: member["id"] for member in owner.call("GET", "/members?per_page=100")}
    for role, person in (("owner", owner), ("leaver", leaver), ("colleague", colleague)):
        member = ids[person.name]
        sql = sql.replace(f"@{role}@", member)
        sql = sql.replace(f"@{role}_user@", psql(f"SELECT user_id FROM auth.members WHERE id = '{member}';"))
    for name, value in (("workspace", workspace), ("customers", customers), ("deals", deals), ("properties", properties)):
        sql = sql.replace(f"@{name}@", str(value))
    psql(sql)
    return workspace


class Worker(threading.Thread):
    """Writes without stopping. Only what crossed the departure counts."""

    def __init__(self, write):
        super().__init__(daemon=True)
        self.write, self.times, self.error, self.stops = write, [], None, threading.Event()

    def run(self):
        try:
            while not self.stops.is_set():
                started = time.perf_counter()
                self.write()
                self.times.append((started, time.perf_counter()))
        except Exception as error:
            self.error = error

    def worst(self, since, until):
        self.stops.set()
        self.join(60)
        if self.error or self.is_alive():
            raise RuntimeError(f"a colleague could not work: {self.error or 'still waiting'}")
        crossed = [end - start for start, end in self.times if end > since and start < until]
        return max(crossed), len(crossed)


def card_mover(colleague, workspace):
    """The colleague moves one card between two stages, the one of the cards of who leaves among them."""
    card, new, other = psql(f"""SELECT d.id, d.stage_id, (SELECT id FROM customers.stages WHERE workspace_id = '{workspace}'
        AND kind = 'open' AND deleted_at IS NULL ORDER BY position LIMIT 1) FROM customers.deals d
        WHERE workspace_id = '{workspace}' ORDER BY position DESC LIMIT 1;""").split("|")
    place = {"version": 1, "to": other}

    def move():
        saved = colleague.call("POST", f"/deals/{card}/place", {"version": place["version"], "stage_id": place["to"], "place": "last"})
        place.update(version=saved["version"], to=new if place["to"] == other else other)

    return Worker(move)


def customer_editor(colleague, workspace):
    customer = psql(f"SELECT id FROM customers.contacts WHERE workspace_id = '{workspace}' ORDER BY whatsapp DESC LIMIT 1;")
    now = {"version": 1, "n": 0}

    def edit():
        saved = colleague.call("PATCH", f"/contacts/{customer}", {"version": now["version"], "notes": f"nota inventada {now['n']}"})
        now.update(version=saved["version"], n=now["n"] + 1)

    return Worker(edit)


# The age of the oldest transaction of the API that holds a customer: the departure takes them right after it begins.
HOLDS = r"""SET application_name = 'watcher';
SELECT 'held ' || coalesce(max(extract(epoch FROM clock_timestamp() - a.xact_start)), 0) FROM pg_stat_activity a
 JOIN pg_locks l USING (pid) WHERE a.usename = 'imobflix_app' AND l.granted AND l.mode IN ('RowShareLock', 'RowExclusiveLock')
 AND l.relation = 'customers.contacts'::regclass \watch interval=0.02
"""


def measure(name, customers, deals, properties, run):
    owner, leaver, colleague = agency()
    workspace = fill(owner, leaver, colleague, customers, deals, properties)
    editor = Person.__new__(Person)  # the same session on another connection
    editor.__dict__.update(colleague.__dict__, api=http.client.HTTPConnection("127.0.0.1", 8080, timeout=120), jar=dict(colleague.jar))
    preview = leaver.call("GET", "/departure-preview")
    workers = [card_mover(colleague, workspace), customer_editor(editor, workspace)]
    watcher = subprocess.Popen([*DATABASE, "-At"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    try:
        watcher.stdin.write(HOLDS)
        watcher.stdin.flush()
        for worker in workers:
            worker.start()
        time.sleep(1)
        log_since, since = time.time(), time.perf_counter()
        leaver.call("POST", "/member-departures/start", {"version": preview["version"], "current_password": leaver.password})
        until = time.perf_counter()
        (card, moves), (customer, edits) = (worker.worst(since, until) for worker in workers)
    finally:
        for worker in workers:
            worker.stops.set()
        # Ending only `docker exec` would leave psql running inside the container.
        psql("SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE application_name = 'watcher';")
    held = max(float(age) for age in re.findall(r"^held ([\d.]+)$", watcher.communicate(timeout=30)[0], re.M))
    rows.append(f"| {name} | {customers} | {deals} | {properties} | {run} | {until - since:.2f} | {held:.2f} | {card:.2f} | {customer:.2f} | "
        f"{moves} + {edits} | {'yes' if held <= LIMIT_S else 'NO'} |\n")
    print(rows[-1], end="", flush=True)
    check(workspace, customers, properties, preview)
    if run == 1:
        slowest(log_since)


def check(workspace, customers, properties, preview):
    """What was measured has to be the whole departure."""
    left = psql(f"SELECT count(*) FROM customers.departure_contacts WHERE workspace_id = '{workspace}';")
    ends = psql(f"""SELECT count(*) FILTER (WHERE belongs_to = 'captor' AND transferred_at IS NOT NULL),
        count(*) FILTER (WHERE belongs_to = 'captor' AND leaving_since IS NOT NULL AND transferred_at IS NULL),
        count(*) FILTER (WHERE belongs_to = 'agency' AND captor_member_id IS NULL)
        FROM properties.properties WHERE workspace_id = '{workspace}';""")
    said = "|".join(str(preview["properties"][fate]["total"]) for fate in ("goes", "held", "stays"))
    if left != str(customers) or ends != said or sum(map(int, ends.split("|"))) != properties:
        raise RuntimeError(f"not the whole departure: {left} customers, properties {ends}, the page said {said}")
    print(f"goes|held|stays of the properties: {ends}")


def slowest(since):
    """The slowest commands of the departure, by the log of the database."""
    log = subprocess.run(["docker", "logs", "--since", f"{since:.3f}", "imobflix-postgres"], text=True, capture_output=True)
    ran = re.findall(r"duration: ([\d.]+) ms  (?:parse|bind|execute) [^:]*: (.*)", log.stdout + log.stderr)
    for ms, sql in sorted(((float(ms), " ".join(sql.split())[:110]) for ms, sql in ran), reverse=True)[:8]:
        print(f"    {ms:7.1f} ms {sql}")


def report():
    table = HEAD + "".join(rows)
    print(table)
    print(subprocess.run(["docker", "stats", "--no-stream", "--format", "{{.Name}} {{.MemUsage}}"], text=True, capture_output=True).stdout)
    if summary := os.environ.get("GITHUB_STEP_SUMMARY"):
        pathlib.Path(summary).write_text(table)


try:
    psql("ALTER SYSTEM SET log_min_duration_statement = 20;")
    psql("SELECT pg_reload_conf();")
    for name, customers, deals, properties, runs in SIZES:
        for run in range(1, runs + 1):
            measure(name, customers, deals, properties, run)
except Exception as error:
    sys.exit(f"stopped: {error}")
finally:
    report()
