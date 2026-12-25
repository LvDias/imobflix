"""Creates one rental through the API, makes 500 of it in the database, and times the pages."""
import http.client, json, os, pathlib, random, re, subprocess, sys, threading, time, uuid
from datetime import date

HERE = pathlib.Path(__file__).parent
DATABASE = ["docker", "exec", "-i", "imobflix-postgres", "psql", "-U", "imobflix", "-d", "imobflix", "-v", "ON_ERROR_STOP=1"]
GOAL_MS, ROUNDS = 150, 100
jar, account = {}, {}


def connect():
    return http.client.HTTPConnection("127.0.0.1", 8080, timeout=60)


api, mail = connect(), http.client.HTTPConnection("127.0.0.1", 8025, timeout=60)


def call(method, path, body=None, connection=None):
    headers = {"Origin": "http://localhost:3000", "Content-Type": "application/json", **account}
    if jar:
        headers["Cookie"] = "; ".join(f"{name}={value}" for name, value in jar.items())
    connection = connection or api
    connection.request(method, "/api" + path, None if body is None else json.dumps(body), headers)
    answer = connection.getresponse()
    text = answer.read()
    for cookie in answer.headers.get_all("Set-Cookie") or []:
        name, value = cookie.split(";")[0].split("=", 1)
        jar[name] = value
    if answer.status >= 300:
        sys.exit(f"{method} {path}: {answer.status} {text[:500]}")
    return json.loads(text) if text else {}


def code(to):
    for _ in range(60):
        mail.request("GET", "/api/v1/search?query=to%3A%22" + to.replace("@", "%40") + "%22")
        found = json.loads(mail.getresponse().read())["messages"]
        if found:
            mail.request("GET", "/api/v1/message/" + found[0]["ID"])
            return re.search(r"\b\d{6}\b", json.loads(mail.getresponse().read())["Text"]).group(0)
        time.sleep(0.5)
    sys.exit("no message to " + to)


def sign_up():
    n = random.randrange(10**7, 10**8)
    email, phone = f"ana.{n}@example.com", f"119{n}"
    legal = (HERE / "../../frontend/lib/legal.ts").read_text()
    call("POST", "/sign-ups", {"name": f"Ana Exemplo {n}", "email": email, "phone": phone,
        "password": f"Senha-longa-{n}!", "terms": True,
        "terms_version": re.search(r'number:\s*"([^"]+)"', legal).group(1)})
    call("POST", "/sign-ups/current/email/confirm", {"code": code(email)})
    call("POST", "/sign-ups/current/phone/confirm", {"code": code(f"55{phone}@whatsapp.localhost")})
    cpf = [random.randrange(10) for _ in range(9)]
    cpf[0] = (cpf[1] + 1) % 10
    for size in (9, 10):
        cpf.append(sum(digit * (size + 1 - i) for i, digit in enumerate(cpf[:size])) * 10 % 11 % 10)
    call("POST", "/workspaces", {"name": f"Imoveis {n}", "document_type": "cpf", "document": "".join(map(str, cpf))})
    account["X-Workspace-Id"] = call("GET", "/me")["data"]["workspace"]["id"]


def month_back(count):
    today = date.today()
    months = today.year * 12 + today.month - 1 - count
    return date(months // 12, months % 12 + 1, 1)


def fill():
    landlord, tenant = (call("POST", "/contacts", {"name": name, "whatsapp": whatsapp})["data"]["id"]
        for name, whatsapp in [("Rui Inventado", "62900000008"), ("Lia Inventada", "62900000007")])
    flat = call("POST", "/properties", {"action_id": str(uuid.uuid4()), "purpose": "rent",
        "category": "apartment", "state": "GO", "city": "Goiânia", "district": "Setor Bueno"})["data"]
    uri = f"/properties/{flat['id']}"
    call("PUT", f"{uri}/owners", {"version": 1, "contact_ids": [landlord]})
    version = call("GET", uri)["data"]["version"]
    first = month_back(119)
    terms = {"kind": "residential", "landlord_ids": [landlord], "tenant_ids": [tenant],
        "starts_on": str(first), "has_no_end": True, "rent_cents": 250_000, "due_day": 1,
        "management": {"rent_receiver": "broker", "fee_cents": None, "fee_percentage": "10.00",
            "fee_base": "rent", "transfer_day": 5}}
    rental = call("POST", f"{uri}/rentals?action_id={uuid.uuid4()}", {"property_version": version, "terms": terms})
    call("PUT", f"{uri}/rentals/{rental['data']['id']}/month-control",
        {"rental_version": 1, "charged_month": "current", "first_month": str(first)[:7]})
    subprocess.run(DATABASE, input=(HERE / "measure_rental_months.sql").read_text(), text=True, check=True)
    counts = "SELECT (SELECT count(*) FROM properties.rentals), (SELECT count(*) FROM properties.rental_months), " \
        "(SELECT count(*) FROM properties.rental_month_records)"
    done = subprocess.run([*DATABASE, "-At", "-c", counts], text=True, check=True, capture_output=True)
    print("rentals|months|records", done.stdout.strip())
    assert done.stdout.strip() == "500|30000|120000", done.stdout


def timed(act):
    act()
    times = []
    for _ in range(ROUNDS):
        start = time.perf_counter()
        act()
        times.append((time.perf_counter() - start) * 1000)
    times.sort()
    return times[ROUNDS // 2 - 1], times[int(ROUNDS * 0.95) - 1], times[-1]


late, transfer = (f"/properties/rental-month-notices?kind={kind}&per_page=5" for kind in ("late", "transfer"))
others = [connect(), connect()]


def home():
    threads = [threading.Thread(target=call, args=("GET", path, None, connection))
        for path, connection in zip((late, transfer), others)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()


sign_up()
fill()
pages = [("Aluguéis do mês", "/properties/rental-months"),
    ("Aluguéis do mês, em atraso", "/properties/rental-months?filter=late"),
    ("Aluguéis do mês, a repassar", "/properties/rental-months?filter=to_transfer"),
    ("Somas", "/properties/rental-months/summary"),
    ("Início, em atraso", late), ("Início, repasses", transfer)]
lines = ["| page | lines | p50, ms | p95, ms | max, ms | p95 within 150 ms |", "|---|---|---|---|---|---|"]
for name, path in pages:
    answer = call("GET", path)
    total = answer["meta"]["total"] if "meta" in answer else answer["data"]["counts"]["to_transfer"]
    if name in ("Aluguéis do mês, a repassar", "Somas", "Início, repasses"):
        assert total == 30_000, (name, total)
    lines.append((name, total, timed(lambda path=path: call("GET", path))))
lines.append(("Início, the two at once", "", timed(home)))
table = "\n".join(line if isinstance(line, str) else
    f"| {line[0]} | {line[1]} | {line[2][0]:.1f} | {line[2][1]:.1f} | {line[2][2]:.1f} | {'yes' if line[2][1] <= GOAL_MS else 'NO'} |"
    for line in lines)
print(table)
memory = subprocess.run(["docker", "stats", "--no-stream", "--format", "{{.Name}} {{.MemUsage}}"], text=True, capture_output=True)
print(memory.stdout)
if summary := os.environ.get("GITHUB_STEP_SUMMARY"):
    pathlib.Path(summary).write_text(table + "\n")
