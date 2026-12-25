"""Times POST /api/dashboard-numbers, straight at the API, in an invented account of three years with five large books.

A slow time never fails the job; a card that is not `ok` does. Not measured: the browser, the network, several people at once, other
accounts in the same database, and a database that has just started, with nothing in memory.
"""
import http.client, json, os, pathlib, random, re, subprocess, sys, time, uuid
from datetime import datetime

HERE = pathlib.Path(__file__).parent
DATABASE = ["docker", "exec", "-i", "imobflix-postgres", "psql", "-U", "imobflix", "-d", "imobflix", "-v", "ON_ERROR_STOP=1", "-At"]
ROUNDS, COUNTED, BOOKS = 20, 3, 5
# 60 readings a minute for each person.
PACE = 1.05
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


def run_file(name, **values):
    sql = (HERE / name).read_text()
    for key, value in values.items():
        sql = sql.replace(f"@{key}@", value)
    psql(sql)


def new_book(name):
    book = call("POST", "/finance/books", {"action_id": str(uuid.uuid4()), "name": name, "kind": "business"})["id"]
    return book, call("POST", f"/finance/books/{book}/accounts", {"name": "Conta inventada"})["id"]


def fill():
    """The account of three years, and the large books. Gives each large book with its credit cards."""
    workspace = account["X-Workspace-Id"]
    call("GET", "/stages")  # the first reading creates them
    member, user = psql(f"SELECT id, user_id FROM auth.members WHERE workspace_id = '{workspace}';").split("|")
    book, bank = new_book("Empresa")
    run_file("measure_dashboard_account.sql", workspace=workspace, book=book, account=bank, member=member, user=user)
    # The base is from before this column.
    psql(f"UPDATE customers.deals SET lost_on = updated_at::date WHERE workspace_id = '{workspace}' AND loss_reason IS NOT NULL;")
    large = []
    for number in range(BOOKS):
        book, bank = new_book(f"Livro grande {number}")
        run_file("measure_dashboard_book.sql", workspace=workspace, book=book, account=bank)
        plastic = psql(f"SELECT id FROM finance.cards WHERE book_id = '{book}' ORDER BY name;").split()
        found = psql(f"SELECT count(*), count(card_id), max(entry_date) - min(entry_date) FROM finance.entries WHERE book_id = '{book}';")
        print(f"book {number}: entries, in credit cards, days: {found}", flush=True)
        if not found.startswith("50000|25000|") or len(plastic) != 10:
            sys.exit("not the book asked for")
        large.append((book, plastic))
    psql("VACUUM (ANALYZE);")
    return large


def card(source, measures, group_by=None, period=None, book=None, plastic=None):
    asked = {"source": source, "measures": measures.split(), "group_by": group_by, "period": period}
    if book:
        asked["filter"] = {"book_id": book, **({"card_id": plastic} if plastic else {})}
    return {name: value for name, value in asked.items() if value is not None}


def of_finance(book):
    money = "finance_results"
    return [*(card(money, measure, period="this_month", book=book) for measure in ("income", "expense", "result")),
        card(money, "income expense", "month", "this_year", book), card(money, "expense", "category", "this_month", book),
        card(money, "income", "category", "this_month", book)]


def scenes_of(large):
    """As the page asks: see `ready-panel.ts` and `catalog.ts`."""
    book, plastic = large[0]
    invoice = card("credit_card", "to_pay", book=book, plastic=plastic[0])
    stages = card("open_deals", "count", "stage")
    closed = card("closed_deals", "count", "month", "this_year")
    others = [stages, closed, card("lost_deals", "count", "reason"), card("lost_deals", "count", "month", "last_12_months"),
        card("customers", "count", "origin"), card("customers", "count", "month", "last_12_months"), card("properties", "count", "status"),
        card("rental_month", "late", period="this_month")]
    this_month = [card(source, "count", period="this_month") for source in ("closed_deals", "lost_deals", "customers")]
    rentals = [card("rental_month", measure, period="this_month") for measure in ("to_receive", "late", "to_transfer", "fee")]
    return {
        "Only the credit card": [invoice],
        "The ready-made dashboard, with the credit card": [*of_finance(book)[:3], invoice, *of_finance(book)[3:5], stages, closed],
        "Full, one large book and its 10 credit cards": [*of_finance(book),
            *(card("credit_card", "to_pay", book=book, plastic=each) for each in plastic), *others],
        "Full, five large books": [each for book, plastic in large for each in
            (card("finance_results", "income expense", "month", "last_12_months", book), card("credit_card", "to_pay", book=book, plastic=plastic[0]))]
            + others + this_month[:2] + rentals[:4],
        "Full, only cards that are read one by one, each with its month before": (this_month * 8)[:24],
    }


def timed(act):
    first = None
    times = []
    for _ in range(ROUNDS + 1):
        time.sleep(PACE)
        started = time.perf_counter()
        act()
        times.append((time.perf_counter() - started) * 1000)
        first = first or times[0]
    times = sorted(times[1:])
    return (times[ROUNDS // 2 - 1] + times[ROUNDS // 2]) / 2, times[-1], first


def get(scene):
    _, text = send("POST", "/dashboard-numbers", {"cards": [{"id": f"c{place}", **each} for place, each in enumerate(scenes[scene])]})
    found = json.loads(text)["data"]
    found = found["cards"] if isinstance(found, dict) else found
    states = [each["state"] for each in found]
    if states != ["ok"] * len(scenes[scene]):
        raise Refused(f"cards that did not come: {[(place, state) for place, state in enumerate(states) if state != 'ok']}")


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


sign_up()
scenes = scenes_of(fill())
result = {scene: attempt(lambda: timed(lambda: get(scene))) for scene in scenes}
counts = counted(scenes)
table = "| dashboard | cards | median, ms | worst of 20, ms | the first, ms | queries | in the database, ms |\n|---|---|---|---|---|---|---|\n"
for scene, times in result.items():
    count, inside = counts.get(scene, (0, 0))
    cells = " | ".join(f"{each:.0f}" for each in times) if isinstance(times, tuple) else f"{times} | |"
    table += f"| {scene} | {len(scenes[scene])} | {cells} | {count} | {inside:.0f} |\n"
print(table, flush=True)
print("### Plans" + explained(scenes), flush=True)
print(subprocess.run(["docker", "stats", "--no-stream", "--format", "{{.Name}} {{.MemUsage}}"], text=True, capture_output=True).stdout)
if summary := os.environ.get("GITHUB_STEP_SUMMARY"):
    pathlib.Path(summary).write_text(table + "\nThe limits: 3 s for each query and 8 s for the reading. The plans are in the log of this step.\n")
if refused := [scene for scene, times in result.items() if not isinstance(times, tuple)]:
    sys.exit(f"not measured: {refused}")
