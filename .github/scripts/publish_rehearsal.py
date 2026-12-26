"""Publishes this version over the one that is on the air, on a machine that is thrown away:
publish_rehearsal.py <folder of the version on the air>, as root.

The version on the air creates the database and people use it by the API. Then only the migration of this version runs,
and every column of before must have the same rows. The API of before, still running, must read the same. Then the rest
is published, with every switch off and the sign-up closed: the rows must be the same after its routines, and so must the pages
that each person reads, whole. The containers of the database and of the files are new, over the same volumes. At the end PROPERTIES_ENABLED is turned on as `deploy.md` says, off and on again, each time by a Deploy.
All the data is invented.

Limits: the database is small, so the time of the migration is the one of a site with few accounts. The pages are not
opened, only the API. It runs as development, only so that the codes go to Mailpit. The tables printed as empty prove
nothing about their rows. The routines are only what runs when the API starts: the alert of the queue waits 10 minutes.
With PROPERTIES_ENABLED off, every route of the properties, of the months and of the agencies' properties is the same 404.
"""
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import time
from datetime import datetime
from types import SimpleNamespace

import restore_rehearsal as rehearsal
from restore_rehearsal import (Agency, Person, ROOT, SUSPEND, SUSPENSION, Terminal, WORK, container, expect, key, mail_sent, new_cnpj,
                               new_cpf, pdf, psql, shell, today)

SITE_FOLDER = f"{WORK}/site"
ADDRESS = {"zip_code": "74000000", "street": "Rua Inventada", "number": "10", "district": "Centro", "city": "Goiânia", "state": "GO"}
# By the name in the board of Ana, in its order: what the migration must write.
SIMPLE = {
    "Novo": "received", "Em contato": "in_contact", "Vistoria marcada": "in_contact", "Proposta": "proposal",
    "Reunião com o banco": "proposal", "Papelada": "documentation", "Entrega das chaves": "documentation",
    "Fechado": "closed", "Perdido": "not_advanced",
}

# What the routines of the API may change alone: the count of attempts that is over.
ROUTINES = {"auth.rate_limits"}
MUST_HAVE_ROWS = {
    "auth.users", "auth.workspaces", "auth.members", "auth.invitations", "auth.sessions", "auth.refresh_tokens",
    "auth.terms_acceptances", "audit.records", "kernel.outbox", "customers.contacts", "customers.contact_documents",
    "customers.contact_labels", "customers.labels", "customers.stages", "customers.deals", "customers.deal_parties",
    "customers.deal_checklist_items", "customers.activities", "customers.follow_ups", "finance.books", "finance.accounts",
    "finance.categories", "finance.entries", "finance.transfers", "finance.commissions",
}
SWITCHES = ("agency_creation_enabled", "departures_enabled", "properties_enabled", "developments_enabled", "rental_months_enabled")


def use_version(folder, image):
    """The same folder with other files, as in the server."""
    shutil.copytree(f"{folder}/deploy", f"{SITE_FOLDER}/deploy", dirs_exist_ok=True)
    os.environ["API_IMAGE"] = image


def required(folder):
    """The variables without which a Deploy stops."""
    with open(f"{folder}/deploy/compose.prod.yml", encoding="utf-8") as file:
        return set(re.findall(r"\$\{(\w+):\?", file.read()))


def storage():
    """The container and the volumes of the database and of the files."""
    found = {}
    for service in ("imobflix-postgres", "imobflix-rustfs"):
        id = container(service)
        mounts = json.loads(shell("docker", "inspect", "-f", "{{json .Mounts}}", id))
        found[service] = id, sorted(mount["Name"] for mount in mounts if mount.get("Name", "").endswith("-data-2"))
    return found


def link_of(guest_email, subject):
    return mail_sent(guest_email, subject, r"#token=\S+").removeprefix("#token=")


def sign_up_invited(name, email, token):
    """With the sign-up closed, only the browser that opened the invitation enters."""
    guest = Person()
    guest.ok("POST", "/opened-invitation", {"token": token})
    guest.sign_up(name, email=email)
    return guest


def suspend_and_lift(person, other):
    """By the commands of the guide."""
    terminal = Terminal()
    terminal.folder = f"{WORK}/suspend-account"
    os.mkdir(terminal.folder, 0o700)
    shutil.copy(f"{ROOT}/docs/ops/suspend-account.sql", terminal.folder)
    account, had = person.workspace, person.ok("GET", "/contacts")
    terminal.run(SUSPENSION, SUSPEND, "echo APPLIED", id=account)
    person.sign_in()
    status, answer = person.call("GET", "/contacts")
    expect((status, answer["error"]["code"]), (403, "account_suspended"), "who has a suspended account signs in and does not open it")
    expect(other.call("GET", "/contacts")[0], 200, "and the others go on")
    terminal.run(SUSPENSION, SUSPEND, "echo APPLIED", instead={"step=suspend": "step=lift"}, id=account)
    expect((person.ok("GET", "/contacts"), len(had)), (had, 1), "lifting the suspension gives the same customer back")


def turn_everything_off():
    with open(f"{WORK}/panel.env", encoding="utf-8") as file:
        lines = [line for line in file if not line.endswith("=true\n") or line.startswith("SIGN_UP_OPEN=")]
    with open(f"{WORK}/panel.env", "w", encoding="utf-8") as file:
        file.writelines(lines)


def deal(person, customer, title):
    return person.ok("POST", "/deals", {"contact_id": customer, "intent": "buy", "property_title": title, "value_cents": 40_000_000})["id"]


def lose(person, id):
    person.ok("POST", f"/deals/{id}/lose", {"version": person.ok("GET", f"/deals/{id}")["version"], "reason": "price"})


def buy_with_a_card(person, book, category):
    """The version on the air already has them. The answer is what a card of the dashboard needs to find it."""
    card = person.ok("POST", f"/finance/books/{book}/cards", {"name": "Cartão Exemplo", "limit": 100_000, "closing_day": 10, "due_day": 20})["id"]
    person.ok("POST", f"/finance/books/{book}/entries", {
        "action_id": key(), "category": category, "date": today(), "amount": 12_000, "description": "Compra inventada",
        "payment_method": "credit_card", "card": card, "status": "pending", "frequency": "once"})
    return {"book_id": book, "card_id": card}


def arrange_a_dashboard(person, card, undated):
    """With the deals lost and what is to be paid of the credit card. The answer is the dashboard as it was saved."""
    asked = [{"id": "lost", "source": "lost_deals", "measures": ["count"], "period": "this_month"},
             {"id": "invoice", "source": "credit_card", "measures": ["to_pay"], "filter": card}]
    drawn = {"kind": "numbers", "width": 3, "height": 3, "chart": "number"}
    person.ok("POST", "/dashboards", {"name": "Painel Inventado", "cards": [{**one, **drawn, "title": one["id"]} for one in asked]})
    [saved] = person.ok("GET", "/dashboards")
    lost, invoice = person.ok("POST", "/dashboard-numbers", {"cards": asked})
    expect((lost["state"], lost["columns"][0]["total"], lost["undated"]), ("ok", 1, undated),
           f"the dashboard counts the deal lost now, and says that {undated} have no day")
    expect((invoice["state"], invoice["columns"][0]["total"], invoice["credit_card"]["name"]), ("ok", 12_000, "Cartão Exemplo"),
           "and what is to be paid of the credit card")
    return saved


def fill_ana():
    """Every area that the version on the air has for an individual account. The answer is the file and where it is."""
    ana = Person()
    ana.sign_up("Ana")
    ana.ok("POST", "/workspaces", {"name": "Conta Inventada", "document_type": "cpf", "document": new_cpf()})
    ana.sign_in()

    stages = {stage["name"]: stage["id"] for stage in ana.ok("GET", "/stages")}
    ana.ok("PATCH", f"/stages/{stages['Visita']}", {"name": "Vistoria marcada"})
    ana.ok("PATCH", f"/stages/{stages['Documentação']}", {"name": "Papelada"})
    for name in ("Reunião com o banco", "Entrega das chaves"):
        ana.ok("POST", "/stages", {"name": name})
    stages = {stage["name"]: stage["id"] for stage in ana.ok("GET", "/stages")}
    middle = [name for name in SIMPLE if name not in ("Novo", "Fechado", "Perdido")]
    ana.ok("PUT", "/stages/order", {"stage_ids": [stages[name] for name in middle]})
    expect([stage["name"] for stage in ana.ok("GET", "/stages")], list(SIMPLE), "Ana renamed, added and moved stages")

    lia = ana.customer("Lia Inventada", document={"type": "cpf", "value": new_cpf()}, rg="1234567", **ADDRESS)
    rui = ana.customer("Rui Inventado", notes="Prefere o Setor Bueno")
    label = ana.ok("POST", "/labels", {"name": "Investidor", "color": "blue"})["id"]
    ana.ok("PATCH", f"/contacts/{rui}/labels", {"add": [label]})
    content = pdf("rg")
    document = ana.upload(f"/contact-documents?kind=identity&contact_id={lia}", "rg.pdf", content)["id"]
    sold, going = deal(ana, lia, "Casa Inventada"), deal(ana, rui, "Apartamento Inventado")
    lose(ana, deal(ana, lia, "Sobrado Inventado"))
    ana.ok("POST", f"/deals/{going}/checklist", {"text": "Pedir a matrícula"})
    ana.ok("POST", "/activities", {"deal_id": going, "kind": "proposal", "text": "Proposta inventada", "occurred_at": "2026-12-01T12:00:00Z"})
    [member] = [one["id"] for one in ana.ok("GET", "/members") if one["is_current_user"]]
    ana.ok("POST", "/follow-ups", {"action": "Ligar", "assignee_id": member, "due_on": "2027-06-01", "contact_id": rui, "deal_id": going, "action_id": key()})
    ana.ok("POST", f"/deals/{going}/place", {"version": ana.ok("GET", f"/deals/{going}")["version"],
                                             "stage_id": stages["Vistoria marcada"], "place": "first"})

    books = [ana.ok("POST", "/finance/books", {"action_id": key(), "name": name, "kind": kind})["id"]
             for name, kind in (("Empresa", "business"), ("Pessoal", "personal"))]
    company, personal = ({one["name"]: one["id"] for one in ana.ok("GET", f"/finance/books/{book}/catalog")["categories"]} for book in books)
    account = ana.ok("POST", f"/finance/books/{books[0]}/accounts", {"name": "Conta Exemplo"})["id"]
    ana.ok("POST", f"/finance/books/{books[0]}/entries", {
        "action_id": key(), "category": company["Marketing"], "date": "2026-11-10", "amount": 12_345, "description": "Anúncio inventado",
        "payment_method": "pix", "status": "settled", "frequency": "once", "account": account})
    ana.card = buy_with_a_card(ana, books[0], company["Marketing"])
    ana.ok("POST", "/finance/transfers", {
        "action_id": key(), "date": "2026-11-12", "amount": 5_000, "status": "settled", "description": "Retirada inventada",
        "sender": {"book": books[0], "category": company["Retiradas dos sócios"]},
        "receiver": {"book": books[1], "category": personal["Outras receitas"]}})
    ana.ok("POST", f"/deals/{sold}/close", {
        "version": ana.ok("GET", f"/deals/{sold}")["version"], "property_title": "Casa Inventada", "sale_value_cents": 40_000_000,
        "fee": {"amount_cents": 1_000_000}, "closed_on": "2026-11-20"})
    for _ in range(30):
        commissions = ana.ok("GET", "/finance/commissions?view=to_review")
        if commissions:
            break
        time.sleep(1)
    [commission] = commissions
    ana.ok("POST", f"/finance/commissions/{commission['id']}/confirmation", {
        "amount": 1_000_000, "book": books[0], "category": company["Vendas diretas"], "date": "2026-11-30", "installments": 1})

    ana.pages = [
        "/me", "/stages", "/labels", "/contacts?per_page=100", "/deals?per_page=100", "/deals/board", f"/deals/{going}/checklist",
        f"/contact-documents?contact_id={lia}", "/audit-records?per_page=100", "/finance/books", "/finance/commissions?view=confirmed",
        *(f"/{kind}/{id}{page}" for kind, id in (("contacts", lia), ("contacts", rui), ("deals", sold), ("deals", going))
          for page in ("", "/timeline")),
        *(f"/finance/books/{book}/{page}" for book in books
          for page in ("catalog", "entries?year=2026&per_page=100", "summary?year=2026&month=11", "cash-flow?year=2026")),
    ]
    return ana, f"/contact-documents/{document}/reveals", hashlib.sha256(content).hexdigest()


def fill_agency():
    dora, caio = Person(), Person()
    dora.sign_up("Dora")
    dora.ok("POST", "/workspaces", {"kind": "agency", "name": "Imobiliária Inventada", "document_type": "cnpj", "document": new_cnpj()})
    dora.sign_in()
    caio.sign_up("Caio")
    Agency.enter(SimpleNamespace(dora=dora), caio)
    mine = caio.customer("Vera Inventada", ownership="me")
    deal(caio, mine, "Sala Inventada")
    dora.customer("Tito Inventado", ownership="agency")
    dora.pages = ["/me", "/members?per_page=100", "/stages", "/contacts?per_page=100", "/deals/board", "/audit-records?per_page=100"]
    caio.pages = ["/me", "/stages", "/contacts?per_page=100", f"/contacts/{mine}", "/deals/board"]
    return dora, caio


def read(person):
    """The whole answers, also with how many pages there are."""
    pages = {}
    for page in person.pages:
        status, pages[page] = person.call("GET", page)
        if status != 200:
            sys.exit(f"GET {page}: {status} {pages[page]}")
    # The only one that this rehearsal turns off: its value is checked apart.
    del pages["/me"]["data"]["agency_creation_enabled"]
    return pages


def expect_same_pages(name, person, before):
    now = read(person)
    differences = [found for page in person.pages if (found := lost(before[page], now[page], page))]
    expect(differences, [], f"{name} reads the same {len(person.pages)} pages as before")


def lost(old, new, where=""):
    """Where the first thing of before is not there any more. This version may add fields."""
    if isinstance(old, dict) and isinstance(new, dict):
        return next(filter(None, (lost(value, new.get(name, "no such field"), f"{where}.{name}") for name, value in old.items())), None)
    if isinstance(old, list) and isinstance(new, list) and len(old) == len(new):
        return next(filter(None, (lost(one, other, f"{where}[{place}]") for place, (one, other) in enumerate(zip(old, new)))), None)
    return None if old == new else f"{where}: {str(old)[:300]} -> {str(new)[:300]}"


def columns():
    """Of each table, except the list of migrations."""
    rows = psql("SELECT format('%I.%I', c.table_schema, c.table_name), string_agg(quote_ident(c.column_name), ', ' ORDER BY c.ordinal_position) "
                "FROM information_schema.columns c JOIN information_schema.tables t USING (table_schema, table_name) "
                "WHERE t.table_type = 'BASE TABLE' AND c.table_name NOT LIKE '%sqlx%' "
                "AND c.table_schema NOT IN ('pg_catalog', 'information_schema') GROUP BY 1 ORDER BY 1")
    return dict(row.split("|", 1) for row in rows.split("\n"))


def rows_of(tables, postgres=None):
    """How many rows each table has, and a hash of all of them, only with these columns."""
    sql = "".join(f"SELECT '{table}', count(*), md5(coalesce(string_agg(r::text, E'\\n' ORDER BY r::text), '')) FROM (SELECT {names} FROM {table}) r;\n"
                  for table, names in tables.items())
    answer = shell("docker", "exec", "-i", postgres or container("imobflix-postgres"), "psql", "-U", "imobflix", "-d", "imobflix",
                   "-v", "ON_ERROR_STOP=1", "-At", input=sql)
    return dict(row.split("|", 1) for row in answer.strip().split("\n"))


def rows_at_rest(tables):
    """When the routines of the API have nothing more to write."""
    before = rows_of(tables)
    for _ in range(20):
        time.sleep(3)
        now = rows_of(tables)
        if now == before:
            return now
        before = now
    sys.exit("the database never rests")


def expect_same_rows(before, now, what, may_change=frozenset()):
    changed = {table: (before[table], now[table]) for table in before if before[table] != now[table] and table not in may_change}
    expect(changed, {}, what)


def migrate():
    """Only the migration of this version, with the API of before still running. The answer is how long it took."""
    rehearsal.compose("up", "-d", "--no-build", "imobflix-migrate", folder=SITE_FOLDER)
    id = container("imobflix-migrate")
    code = shell("docker", "wait", id).strip()
    print(subprocess.run(["docker", "logs", id], text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT).stdout[-3000:], flush=True)
    expect(code, "0", "the migration ended well")
    start, end = (datetime.fromisoformat(moment[:26].rstrip("Z") + "+00:00")
                  for moment in shell("docker", "inspect", "-f", "{{.State.StartedAt}} {{.State.FinishedAt}}", id).split())
    return (end - start).total_seconds()


def simple_stages(person):
    """In the order of the board."""
    rows = psql(f"SELECT name, simple_stage FROM customers.stages WHERE workspace_id = '{person.workspace}' AND deleted_at IS NULL ORDER BY position")
    return [tuple(row.split("|")) for row in rows.split("\n")]


def versions():
    return int(psql("SELECT sum((xpath('//n/text()', query_to_xml(format('SELECT count(*) AS n FROM %I.%I', schemaname, tablename), "
                    "false, false, '')))[1]::text::int) FROM pg_tables WHERE tablename LIKE '%sqlx%'"))


def deploy_with(people, properties_enabled):
    """The Deploy after a change in the panel. The answer is the variables of the API that is running."""
    rehearsal.deploy(SITE_FOLDER)
    for name, person in people.items():
        # The access cookie may have ended meanwhile.
        expect(person.call("POST", "/sessions/refresh")[0], 204, f"the session of {name} goes on after the Deploy")
        # Never in an agency, which has a switch of its own.
        has_properties = properties_enabled and name == "Ana"
        wanted = {**dict.fromkeys(SWITCHES, False), "properties_enabled": has_properties}
        me = person.ok("GET", "/me")
        expect({switch: me[switch] for switch in SWITCHES}, wanted, f"for {name}, properties are {'on' if has_properties else 'off'}")
    return json.loads(shell("docker", "inspect", "-f", "{{json .Config.Env}}", container("imobflix-api")))


def turn_properties_on_and_off(ana, people, tables):
    """Over accounts that already had customers and deals."""
    # What Ana does here is written in her audit, page after page.
    ana.pages = [page for page in ana.pages if not page.startswith("/audit-records")]
    rows_at_rest(tables)
    before = {name: read(person) for name, person in people.items()}
    [rui] = [one["id"] for one in ana.ok("GET", "/contacts?per_page=100") if one["name"] == "Rui Inventado"]

    print("\n=== Properties on", flush=True)
    panel = {"PROPERTIES_ENABLED": "true", "API_MEMORY_LIMIT": "3g", "PROPERTY_PHOTOS_TOTAL_GB": "5", "SIGN_UP_OPEN": "false"}
    for name, value in panel.items():
        rehearsal.turn(name, value)
    running = deploy_with(people, True)
    # The limit of the memory is of the container, and not one of its variables.
    missing = [f"{name}={value}" for name, value in panel.items() if name != "API_MEMORY_LIMIT" and f"{name}={value}" not in running]
    expect(missing, [], "the API has what was set in the panel")
    limits = shell("docker", "inspect", "-f", "{{.HostConfig.Memory}} {{.HostConfig.MemorySwap}}", container("imobflix-api")).strip()
    expect(limits, "3221225472 3221225472", "the API may use 3 GB, and no swap on top")
    stranger = {"name": "Ivo Inventado", "email": "ivo@example.com", "phone": "11912345678", "password": "Senha-longa-inventada!",
                "terms": True, "terms_version": ana.ok("GET", "/terms")["version"]}
    status, answer = Person().call("POST", "/sign-ups", stranger)
    expect((status, answer["error"]["code"]), (403, "sign_up_closed"), "nobody new signs up without an invitation")

    house = ana.property(rui, street="Rua Inventada")
    album = f"{house}/photos"
    owner = SimpleNamespace(ana=ana)
    rehearsal.Account.send_photo(owner, album, 10)
    saved, photos = ana.ok("GET", house), rehearsal.Account.photos(owner, album)
    opens = [len(versions) > 0 and all(isinstance(version, str) for version in versions) for versions in photos]
    expect(opens, [True], "Ana registers a property of Rui, and every version of its photo opens")
    agency = [people[name].call("GET", "/properties")[0] for name in ("Dora", "Caio")]
    expect(agency, [404, 404], "an agency still has no properties")

    print("\n=== Properties off again", flush=True)
    turn_everything_off()
    deploy_with(people, False)
    for name, person in people.items():
        expect_same_pages(name, person, before[name])
    expect([ana.call("GET", page)[0] for page in ("/properties", house, album)], [404] * 3, "the property of Ana does not open")

    print("\n=== Properties on again", flush=True)
    rehearsal.turn("PROPERTIES_ENABLED", "true")
    deploy_with(people, True)
    expect(ana.ok("GET", house), saved, "the property of Ana is the same as before")
    expect(rehearsal.Account.photos(owner, album), photos, "its photo opens, the same as before")


def main():
    [published] = sys.argv[1:]
    # Only this one, for there to be an agency.
    rehearsal.prepare(["AGENCY_CREATION_ENABLED"])
    use_version(published, "imobflix-api:published")
    rehearsal.deploy(SITE_FOLDER)
    ana, file, content = fill_ana()
    dora, caio = fill_agency()
    people = {"Ana": ana, "Dora": dora, "Caio": caio}
    expect(rehearsal.digest(ana.ok("POST", file)["url"]), content, "the file of the customer opens")
    dora.ok("POST", "/invitations", {"email": "gil@example.com", "role": "broker"})
    of_gil = link_of("gil@example.com", "Você recebeu um convite no Imobflix")
    # As it is on the air. Nothing else of the panel changes until the end of the publication.
    rehearsal.turn("SIGN_UP_OPEN", "false")
    rehearsal.deploy(SITE_FOLDER)
    expect(required(ROOT) - required(published), {"SIGN_UP_OPEN"}, "only the variable that is already there became mandatory")

    print("\n=== Only the migration", flush=True)
    tables, had = columns(), versions()
    # The audit of what they did is written a moment later: the pages are read when nothing more comes.
    rows_at_rest(tables)
    before = {name: read(person) for name, person in people.items()}
    rows = rows_at_rest(tables)
    empty = {table for table, row in rows.items() if row.startswith("0|")}
    print(f"EMPTY, so nothing is proved about their rows: {', '.join(sorted(empty))}", flush=True)
    expect((MUST_HAVE_ROWS & empty, MUST_HAVE_ROWS - set(rows)), (set(), set()), f"the {len(MUST_HAVE_ROWS)} tables that matter have rows")
    turn_everything_off()
    kept = storage()
    use_version(ROOT, "imobflix-api:e2e")
    seconds = migrate()
    after = rows_of(tables)
    expect_same_rows(rows, after, f"the migration kept every row, in the columns of before, of the {len(rows) - len(empty)} tables that have rows")
    expect(versions() - had, 4, "4 migrations ran")
    print(f"MEASURED: the migration took {seconds:.1f} s, with {sum(int(row.split('|')[0]) for row in rows.values())} rows", flush=True)
    standard = [("Novo", "received"), ("Em contato", "in_contact"), ("Visita", "visit"), ("Proposta", "proposal"),
                ("Documentação", "documentation"), ("Fechado", "closed"), ("Perdido", "not_advanced")]
    expect(simple_stages(dora), standard, "each stage of the agency has the right simple stage")

    print("\n=== The API of before, over the new database", flush=True)
    for name, person in people.items():
        expect_same_pages(name, person, before[name])

    print("\n=== The rest of the version, with every switch off", flush=True)
    rehearsal.deploy(SITE_FOLDER)
    for service, (id, volumes) in storage().items():
        expect((id != kept[service][0], volumes, len(volumes)), (True, kept[service][1], 1), f"{service} is a new container over the same volume")
    expect_same_rows(rows, rows_at_rest(tables), "the routines that run when the API starts changed no row of before", ROUTINES)
    # The access cookie lasts 15 minutes: who comes back later has only the other one.
    for name, person in people.items():
        person.cookies = {cookie: value for cookie, value in person.cookies.items() if cookie.endswith("refresh")}
        expect((len(person.cookies), person.call("POST", "/sessions/refresh")[0]), (1, 204), f"the session of {name} goes on, without the password")
        me = person.ok("GET", "/me")
        expect({switch: me[switch] for switch in SWITCHES}, dict.fromkeys(SWITCHES, False), f"every switch is off for {name}")
        expect_same_pages(name, person, before[name])
    expect(rehearsal.digest(ana.ok("POST", file)["url"]), content, "the file of the customer still opens, the same")
    for page in ("/properties", "/properties/side-requests", "/properties/rental-months", "/developments"):
        expect([person.call("GET", page)[0] for person in people.values()], [404] * 3, f"{page} is off for everybody")
    status, answer = caio.call("POST", "/member-departures/start", {"version": "0", "current_password": caio.password})
    expect((status, answer["error"]["code"], caio.call("GET", "/contacts")[0]), (409, "refused", 200), "nobody leaves an agency")

    nina = ana.customer("Nina Inventada")
    lose(ana, deal(ana, nina, "Terreno Inventado"))
    # The other one was lost before the publication.
    saved = arrange_a_dashboard(ana, ana.card, undated=1)
    expect([person.ok("GET", "/dashboards") for person in (dora, caio)], [[], []], "nobody else has a dashboard")
    ana.ok("POST", "/stages", {"name": "Pós-venda"})
    expect(simple_stages(ana)[-3], ("Pós-venda", "documentation"), "Ana goes on using it: a customer, a deal and a stage")
    ana.sign_in()
    expect(ana.ok("GET", f"/contacts/{nina}")["name"], "Nina Inventada", "and signs in again")
    stranger = {"name": "Ivo Inventado", "email": "ivo@example.com", "phone": "11912345678", "password": "Senha-longa-inventada!",
                "terms": True, "terms_version": ana.ok("GET", "/terms")["version"]}
    status, answer = Person().call("POST", "/sign-ups", stranger)
    expect((status, answer["error"]["code"]), (403, "sign_up_closed"), "the sign-up is still closed")
    gil = sign_up_invited("Gil", "gil@example.com", of_gil)
    opened = gil.ok("POST", "/opened-invitation", {"token": of_gil})
    rule = opened.get("rule")
    gil.ok("POST", "/opened-invitation/accept", {"invitation_id": opened["id"], "rule": rule and {"accepted": True, **rule}})
    gil.sign_in()
    expect(gil.workspace, dora.workspace, "an invitation sent before the publication still lets a broker into the agency")
    ana.ok("POST", "/invitations", {"email": "eva@example.com", "kind": "own_account"})
    eva = sign_up_invited("Eva", "eva@example.com", link_of("eva@example.com", "Convite para criar sua conta no Imobflix"))
    agency = {"kind": "agency", "name": "Outra Imobiliária Inventada", "document_type": "cnpj", "document": new_cnpj()}
    status, answer = eva.call("POST", "/workspaces", agency)
    expect((status, answer["error"]["code"]), (403, "agency_unavailable"), "nobody creates an agency")
    eva.ok("POST", "/workspaces", {"name": "Conta Nova Inventada", "document_type": "cpf", "document": new_cpf()})
    eva.sign_in()
    eva.ok("GET", "/stages")  # an account gets its stages the first time they are read
    expect(simple_stages(eva), standard, "who was invited only to create an account has it, with its stages")
    eva.customer("Lia de Eva")
    suspend_and_lift(eva, ana)
    turn_properties_on_and_off(ana, people, tables)
    expect(ana.ok("GET", "/dashboards"), [saved], "the dashboard of Ana is as she left it after three more Deploys")
    print("\nThe rows of before are the same after the migration and after the routines, and three people read the same by the API,\n"
          "also after properties were turned on and off.")


if __name__ == "__main__":
    main()
