"""Times what a person opens every day, in one invented account of three years, straight at the API.

A slow time never fails the job. Not measured: the browser, Caddy, the network, several people at once, other accounts in the
same database, and cards with invoices.
"""
import concurrent.futures, http.client, json, os, pathlib, random, re, subprocess, sys, threading, time, uuid
from datetime import datetime, timedelta, timezone

HERE = pathlib.Path(__file__).parent
DATABASE = ["docker", "exec", "-i", "imobflix-postgres", "psql", "-U", "imobflix", "-d", "imobflix", "-v", "ON_ERROR_STOP=1", "-At"]
ROUNDS, COUNTED, SLOW_MS = 20, 5, 100
jar, account = {}, {}


class Refused(Exception):
    pass


def connect(port=8080):
    return http.client.HTTPConnection("127.0.0.1", port, timeout=60)


api, mail = connect(), connect(8025)


def send(method, path, body=None, connection=None):
    headers = {"Origin": "http://localhost:3000", "Content-Type": "application/json", **account}
    if jar:
        headers["Cookie"] = "; ".join(f"{name}={value}" for name, value in jar.items())
    connection = connection or api
    connection.request(method, "/api" + path, None if body is None else json.dumps(body), headers)
    answer = connection.getresponse()
    text = answer.read()
    if answer.status >= 300:
        raise Refused(f"{answer.status} {text[:200]}")
    return answer, text


def call(method, path, body=None):
    answer, text = send(method, path, body)
    for cookie in answer.headers.get_all("Set-Cookie") or []:
        name, value = cookie.split(";")[0].split("=", 1)
        jar[name] = value
    return json.loads(text).get("data") if text else None


def code(to):
    for _ in range(60):
        mail.request("GET", "/api/v1/search?query=to%3A%22" + to.replace("@", "%40") + "%22")
        if found := json.loads(mail.getresponse().read())["messages"]:
            mail.request("GET", "/api/v1/message/" + found[0]["ID"])
            return re.search(r"\b\d{6}\b", json.loads(mail.getresponse().read())["Text"]).group(0)
        time.sleep(0.5)
    sys.exit("no message to " + to)


def psql(sql):
    done = subprocess.run(DATABASE, input=sql, text=True, capture_output=True)
    if done.returncode:
        sys.exit(done.stderr[:3000])
    return done.stdout.strip()


def sign_up():
    n = random.randrange(10**7, 10**8)
    email, phone = f"ana.{n}@example.com", f"119{n}"
    legal = (HERE / "../../frontend/lib/legal.ts").read_text()
    call("POST", "/sign-ups", {"name": f"Ana Exemplo {n}", "email": email, "phone": phone, "password": f"Senha-longa-{n}!",
        "terms": True, "terms_version": re.search(r'number:\s*"([^"]+)"', legal).group(1)})
    call("POST", "/sign-ups/current/email/confirm", {"code": code(email)})
    call("POST", "/sign-ups/current/phone/confirm", {"code": code(f"55{phone}@whatsapp.localhost")})
    cpf = [random.randrange(10) for _ in range(9)]
    cpf[0] = (cpf[1] + 1) % 10
    for size in (9, 10):
        cpf.append(sum(digit * (size + 1 - i) for i, digit in enumerate(cpf[:size])) * 10 % 11 % 10)
    call("POST", "/workspaces", {"name": f"Imoveis {n}", "document_type": "cpf", "document": "".join(map(str, cpf))})
    account["X-Workspace-Id"] = call("GET", "/me")["workspace"]["id"]


def fill():
    workspace = account["X-Workspace-Id"]
    book = call("POST", "/finance/books", {"action_id": str(uuid.uuid4()), "name": "Empresa", "kind": "business"})["id"]
    bank = call("POST", f"/finance/books/{book}/accounts", {"name": "Conta inventada"})["id"]
    call("GET", "/stages")  # the first reading creates them
    member, user = psql(f"SELECT id, user_id FROM auth.members WHERE workspace_id = '{workspace}';").split("|")
    sql = (HERE / "measure_daily_reads.sql").read_text()
    for name, value in (("workspace", workspace), ("book", book), ("account", bank), ("member", member), ("user", user)):
        sql = sql.replace(f"@{name}@", value)
    psql(sql)
    tables = {"customers.contacts": 3000, "customers.deals": 2000, "customers.follow_ups": 6000, "finance.entries": 20000,
        "properties.properties": 300, "properties.photos": 3000, "properties.rentals": 60, "properties.rental_months": 1440}
    found = psql("SELECT " + ", ".join(f"(SELECT count(*) FROM {table})" for table in tables) + ";")
    if found != "|".join(map(str, tables.values())):
        sys.exit(f"not the account asked for: {list(tables)} {found}")
    return book, psql(f"SELECT id FROM customers.contacts WHERE workspace_id = '{workspace}' AND name = 'Cliente Inventado 1';")


def pages_of(book, full):
    # As the screens ask: see the `api` folder of each feature. The month before, which is whole on any day.
    today = datetime.now(timezone(timedelta(hours=-3)))
    before = today.replace(day=1) - timedelta(days=1)
    in_book, month = f"/finance/books/{book}", f"year={before.year}&month={before.month}"
    of_months = "/properties/rental-months"
    frame = ["/me", "/finance/books", "/finance/charge-notices?per_page=5", "/finance/commissions?view=to_review&per_page=1", "/terms"]
    return {
        "Início": [*frame, "/follow-ups?when=until_today&assignee=me&page=1&per_page=100", "/contacts/birthdays?page=1&per_page=100",
            "/deals?stopped=true&sort=longest_stopped&page=1&per_page=5", "/stages", "/contacts?per_page=1",
            "/properties/authorization-notices?page=1&per_page=5", "/properties/rental-notices?page=1&per_page=5",
            "/properties/rental-month-notices?kind=late&per_page=5", "/properties/rental-month-notices?kind=transfer&per_page=5",
            "/developments/price-list-notices?page=1&per_page=5", "/properties?arrival=pending&page=1&per_page=1",
            "/properties?status=all&page=1&per_page=1", "/profile"],
        "Clientes": ["/contacts?page=1&per_page=20", "/labels"],
        "Clientes, última página": ["/contacts?page=150&per_page=20"],
        "Clientes, busca por nome": ["/contacts?text=inventado%2029&page=1&per_page=20"],
        "Ficha de um cliente cheio": [f"/contacts/{full}", f"/contacts/{full}/timeline?page=1", f"/contacts/{full}/consents?page=1",
            f"/deals?contact_id={full}&page=1&per_page=10", f"/follow-ups?contact_id={full}&page=1", f"/contact-documents?contact_id={full}",
            f"/properties/of-owner/{full}?page=1", f"/properties/rentals-of/{full}?page=1", "/stages", "/members?page=1&per_page=100"],
        "Quadro": ["/deals/board", "/stages", "/members?page=1&per_page=100", "/labels"],
        "Lançamentos do mês": [f"{in_book}/entries?{month}&page=1&per_page=20", f"{in_book}/catalog"],
        "Lançamentos do ano": [f"{in_book}/entries?year={before.year}&page=1&per_page=20"],
        "Resumo": [f"{in_book}/summary?{month}", f"{in_book}/cash-flow?year={before.year}"],
        "Comissões a revisar": ["/finance/commissions?view=to_review&page=1&per_page=20"],
        "Comissões confirmadas": ["/finance/commissions?view=confirmed&page=1&per_page=20"],
        "Imóveis": ["/properties?page=1&per_page=20", "/properties/places", "/properties/removed?page=1&per_page=1"],
        "Aluguéis do mês": [f"{of_months}?due_month={today:%Y-%m}&filter=all&page=1&per_page=20", f"{of_months}/summary?due_month={today:%Y-%m}"],
    }


def timed(act):
    act()
    times = []
    for _ in range(ROUNDS):
        started = time.perf_counter()
        act()
        times.append((time.perf_counter() - started) * 1000)
    times.sort()
    return (times[ROUNDS // 2 - 1] + times[ROUNDS // 2]) / 2, times[-1]


own = threading.local()


def get(path):
    if not hasattr(own, "api"):
        own.api = connect()
    try:
        return send("GET", path, connection=own.api)
    except http.client.HTTPException:
        del own.api
        raise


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
            time.sleep(0.02)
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


def together(paths):
    """The whole page: every request at once, each on its own connection."""
    with concurrent.futures.ThreadPoolExecutor(len(paths)) as browser:
        return timed(lambda: [answer.result() for answer in [browser.submit(get, path) for path in paths]])


def cells(result):
    return f"{result[0]:.0f} | {result[1]:.0f}" if isinstance(result, tuple) else f"{result} |"


sign_up()
book, full = fill()
pages = pages_of(book, full)
paths = list(dict.fromkeys(path for of_page in pages.values() for path in of_page))


def name_of(text):
    return text.replace(book, "{book}").replace(full, "{contact}")


alone = {path: attempt(lambda: timed(lambda: get(path))) for path in paths}
whole = {page: attempt(lambda: together(of_page)) for page, of_page in pages.items()}
report = "### Each page whole, its requests at once\n\n| page | requests | median, ms | worst of 20, ms |\n|---|---|---|---|\n"
report += "".join(f"| {page} | {len(of_page)} | {cells(whole[page])} |\n" for page, of_page in pages.items())
print(report, flush=True)
counts = counted(paths)
table = "### Each route alone\n\n| route | median, ms | worst of 20, ms | queries | in the database, ms |\n|---|---|---|---|---|\n"
order = sorted(paths, key=lambda path: -alone[path][0] if isinstance(alone[path], tuple) else float("-inf"))
for path in order:
    count, inside = counts.get(path, (None, None))
    table += f"| {name_of(path)} | {cells(alone[path])} | {'' if count is None else count} | {'' if inside is None else f'{inside:.0f}'} |\n"
print(table, flush=True)
slow = [path for path in order if isinstance(alone[path], tuple) and alone[path][1] > SLOW_MS]
plans = f"### Plans of the {len(slow)} routes with a time over {SLOW_MS} ms\n" + (name_of(explained(slow)) if slow else "")
print(plans, flush=True)
print(subprocess.run(["docker", "stats", "--no-stream", "--format", "{{.Name}} {{.MemUsage}}"], text=True, capture_output=True).stdout)
if summary := os.environ.get("GITHUB_STEP_SUMMARY"):
    pathlib.Path(summary).write_text(report + "\n" + table + "\nThe plans are in the log of this step.\n")
