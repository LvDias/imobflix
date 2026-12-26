"""Times what an agency reads about who left, straight at the API, in two invented agencies with 200 departures each.

Only the page of the largest departure, before and after 400 requests, and which plan the query of its deals used. PLAN says
whether the API keeps the plan (as before) or not.
A slow time never fails the job; an answer other than the expected one does. Not measured: the browser, the network, several people
at once, many notices in the list, and a database that has just started, with nothing in memory.
"""
import http.client, json, os, pathlib, random, re, subprocess, sys, time
from datetime import datetime

HERE = pathlib.Path(__file__).parent
DATABASE = ["docker", "exec", "-i", "imobflix-postgres", "psql", "-U", "imobflix", "-d", "imobflix", "-v", "ON_ERROR_STOP=1"]
ROUNDS, COUNTED, PACE = 20, 3, 0.1
LEGAL = re.search(r'number:\s*"([^"]+)"', (HERE / "../../frontend/lib/legal.ts").read_text()).group(1)


class Refused(Exception):
    pass


class Person:
    """One signed-in browser."""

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
            raise Refused(f"{method} {path}: {answer.status} {text[:500]}")
        return json.loads(text) if text else None

    def enter(self):
        self.account["X-Workspace-Id"] = self.call("GET", "/me")["data"]["workspace"]["id"]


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


def agency(name):
    owner = Person(name)
    owner.call("POST", "/workspaces", {"kind": "agency", "name": "Imobiliaria Inventada", "document_type": "cnpj", "document": cnpj()})
    owner.enter()
    owner.call("GET", "/stages")  # the first reading creates them
    workspace = owner.account["X-Workspace-Id"]
    member, user = psql(f"SELECT id, user_id FROM auth.members WHERE workspace_id = '{workspace}';").split("|")
    sql = (HERE / "measure_departures_waiting.sql").read_text()
    for key, value in (("workspace", workspace), ("owner_user", user), ("owner", member)):
        sql = sql.replace(f"@{key}@", value)
    psql(sql)
    return owner, workspace


def paths_of(workspace):
    largest = psql(f"""SELECT departure_id FROM customers.departure_settlements WHERE workspace_id = '{workspace}'
        GROUP BY 1 ORDER BY count(*) DESC LIMIT 1;""")
    return {
        "The numbers of the first page": "/owner-notices?unseen=true&per_page=1",
        "The page of the largest departure": f"/member-departures/{largest}",
        "The list of departures": "/member-departures",
    }


def check(paths):
    """The data is the one asked for, and the API reads it."""
    waiting = owner.call("GET", paths["The numbers of the first page"])["waiting_in_departures"]
    print("waiting:", waiting, flush=True)
    if waiting != {"customer_requests": 30, "erasures_to_confirm": 40, "deals_to_answer": 200}:
        sys.exit("not the numbers asked for")
    page = owner.call("GET", paths["The page of the largest departure"])
    order = [deal["in_agency"]["waits_for_agency"] for deal in page["deals"]]
    if len(order) != 500 or order != sorted(order, reverse=True) or sum(order) != page["data"]["deals_to_answer"] or not any(order):
        sys.exit("not the page asked for")


def get(scene):
    owner.call("GET", paths[scene])


def timed(act):
    times = []
    for _ in range(ROUNDS + 1):
        time.sleep(PACE)
        started = time.perf_counter()
        act()
        times.append((time.perf_counter() - started) * 1000)
    first, times = times[0], sorted(times[1:])
    return (times[ROUNDS // 2 - 1] + times[ROUNDS // 2]) / 2, times[-1], first


def attempt(act):
    """What was refused is written in the table, and the others go on."""
    try:
        return act()
    except (Refused, OSError, http.client.HTTPException) as error:
        return str(error).replace("|", "/").replace("\n", " ") or type(error).__name__


def setting(name, value):
    psql(f"ALTER SYSTEM SET {name} = {value};\nSELECT pg_reload_conf();")
    time.sleep(1.5)


def windows(paths, times):
    """When each request ran: the log of the database has the time of each query, and nothing else runs then."""
    ran = {path: [] for path in paths}
    for path in paths:
        for _ in range(times):
            time.sleep(PACE)
            since = time.time()
            if isinstance(attempt(lambda: get(path)), str):
                break
            ran[path].append((since, time.time()))
    time.sleep(0.5)
    return ran


def logged(since):
    log = subprocess.run(["docker", "logs", "--since", f"{since:.3f}", "imobflix-postgres"], text=True, capture_output=True)
    lines = re.findall(r"^(\d{4}-\d\d-\d\d \d\d:\d\d:\d\d\.\d{3}) \S+ \[\d+\] LOG:  duration: ([\d.]+) ms  (.*?)(?=^\d{4}-\d\d-\d\d |\Z)",
        log.stdout + log.stderr, re.S | re.M)
    return [(datetime.fromisoformat(at + "+00:00").timestamp(), float(ms), text.strip()) for at, ms, text in lines]


def within(lines, window):
    # The log cuts the time at the millisecond.
    return [(ms, text) for at, ms, text in lines if window[0] - 0.001 <= at <= window[1]]


def counted(paths):
    since = time.time()
    setting("log_min_duration_statement", 0)
    ran = windows(paths, COUNTED)
    lines = logged(since)
    setting("log_min_duration_statement", -1)
    result = {}
    for path, runs in ran.items():
        each = []
        for window in runs:
            of_request = within(lines, window)
            queries = [text for _, text in of_request if re.match(r"(execute [^:]*|statement): (?!BEGIN|COMMIT|ROLLBACK|SET )", text)]
            each.append((len(queries), sum(ms for ms, _ in of_request)))
        if each:
            # A routine of the API may ask something at the same moment: the smallest count is of the request alone.
            result[path] = min(each)
    return result


def explained(paths):
    since = time.time()
    setting("auto_explain.log_min_duration", 0)
    ran = windows(paths, 1)
    lines = [(at, ms, text) for at, ms, text in logged(since) if text.startswith("plan:")]
    setting("auto_explain.log_min_duration", -1)
    text = ""
    for path, runs in ran.items():
        plans = sorted((plan for window in runs for plan in within(lines, window)), reverse=True)
        text += f"\n#### {path}\n\nThe 3 slowest of {len(plans)} queries.\n"
        for ms, plan in plans[:3]:
            text += f"\n{ms:.1f} ms\n\n```\n{plan[:12000]}\n```\n"
    return text


def measure(title):
    result = {scene: attempt(lambda: timed(lambda: get(scene))) for scene in paths}
    counts = counted(paths)
    table = f"### {title}\n\n| what | median, ms | worst of 20, ms | the first, ms | queries | in the database, ms |\n|---|---|---|---|---|---|\n"
    for scene, times in result.items():
        count, inside = counts.get(scene, (0, 0))
        cells = " | ".join(f"{each:.0f}" for each in times) if isinstance(times, tuple) else f"{times} | |"
        table += f"| {scene} | {cells} | {count} | {inside:.0f} |\n"
    print(table, flush=True)
    print(f"### Plans: {title}" + explained(paths), flush=True)
    if summary := os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(summary, "a") as file:
            file.write(table + "\n")
    return [scene for scene, times in result.items() if not isinstance(times, tuple)]


agency("Bia")
owner, workspace = agency("Ana")
print(psql("SELECT relname, n_live_tup FROM pg_stat_user_tables WHERE relname LIKE 'departure%' OR relname = 'broker_requests' ORDER BY 1;"))
paths = paths_of(workspace)
check(paths)
page = {name: path for name, path in paths.items() if name == "The page of the largest departure"}
scene = next(iter(page))
paths = page


def plans_of_the_deals(times):
    """The plan that each request used for the deals, and how long it took with the measuring on."""
    since = time.time()
    setting("auto_explain.log_min_duration", 0)
    ran = windows(page, times)
    lines = logged(since)
    setting("auto_explain.log_min_duration", -1)
    found = [(ms, text) for window in ran[scene] for ms, text in within(lines, window)
        if text.startswith("plan:") and "recorded_title" in text]
    if len(found) != times:
        sys.exit(f"{len(found)} plans of the deals in {times} requests")
    # A plan kept for every departure names the parameter; one made for this departure has its value.
    kept = [ms for ms, text in found if "(departure_id = $2)" in text]
    fresh = [ms for ms, text in found if "(departure_id = $2)" not in text]
    return kept, fresh


def said(times):
    return f"{len(times)} of them, {min(times):.0f} to {max(times):.0f} ms" if times else "none"


refused = measure("Before the plan is kept")
# Postgres compares the two only from the sixth time on, in each connection.
for _ in range(400):
    get(scene)
refused += measure("After 400 requests")
if refused:
    sys.exit(f"not measured: {refused}")
kept, fresh = plans_of_the_deals(20)
summary = f"Plans of the deals in 20 requests. Kept for every departure: {said(kept)}. Made for this one: {said(fresh)}.\n"
print(summary, flush=True)
if path := os.environ.get("GITHUB_STEP_SUMMARY"):
    with open(path, "a") as file:
        file.write(summary)
if os.environ["PLAN"] == "fresh" and kept:
    sys.exit("the plan is still kept")
if os.environ["PLAN"] == "kept" and not kept:
    print("NOT PROVED: Postgres kept no plan here, so the two cannot be compared")
