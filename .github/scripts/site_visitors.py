"""Measures criterion 66 of docs/product/broker-site.md, on a machine that is thrown away: site_visitors.py, as root.

40 visitors open the pages and the photos of the site of a broker, while 180 connections from three more addresses take the
largest photo and hardly read it. Meanwhile the broker uses the panel. It fails when the API passes 80% of its memory limit, which is
the room that docs/ops/deploy.md asks for, when a container stops, when a page does not open, or when the panel takes longer than
150 ms in p95 and twice what it took alone. Before it, an account out of the list has no site; after it, the emergency stop closes it.

The images, the Compose, the memory and the processors are the ones of production, with 3 GB for the API, as Imóveis asks for.
It runs as development, only so that the codes go to Mailpit. All the data is invented.

Limits: the visitors share the processor with the server, so the times are worse than the ones of a server alone. They keep no
photo, which a browser does, and do not ask for the scripts and styles. The account of the panel is small. Photos refused because too
many were asked for at once are counted and shown, and do not fail: the browser shows "Foto indisponível" in their place.
"""
import random
import re
import socket
import time
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor
from http.client import HTTPException

import restore_rehearsal as rehearsal
from restore_rehearsal import ROOT, SITE, container, expect, expect_that, new_cpf, pdf, png, send, shell

VISITORS, SLOW_ADDRESSES, SLOW_EACH = 40, 3, 60
ALONE, TOGETHER = 20, 120
PANEL = ("/me", "/stages", "/contacts?per_page=100", "/properties", "/site/listings")
PANEL_GOAL_MS, ROOM = 150, 0.8
SERVICES = ("imobflix-api", "imobflix-web", "imobflix-caddy")
ADDRESS = "ana-inventada"
HOME = f"/corretor/{ADDRESS}"

of_the_restore = rehearsal.compose_command
rehearsal.compose_command = lambda *arguments, folder=ROOT: [
    *of_the_restore(folder=folder), "-f", f"{ROOT}/.github/scripts/site_visitors.compose.yml", *arguments]


def photo(shade):
    """1920 x 1280, in random squares, to take about as much as a real one. Zero: a point each, which takes the most."""
    side = 8 if shade else 1
    rows = (b"\0" + b"".join(random.randbytes(3) * side for _ in range(1920 // side)) for _ in range(1280 // side))
    return png(1920, 1280, b"".join(row * side for row in rows))


rehearsal.picture = photo


def ask(path, address):
    """The status and the text. Caddy takes the address from the header, as from the proxy of EasyPanel."""
    try:
        status, _, content = send(f"{SITE}{path}", headers={"X-Forwarded-For": address})
        return status, content
    except (OSError, HTTPException) as error:
        return type(error).__name__, b""


def photos_of(html, width):
    """One copy of each photo, of this width or the next one."""
    copies = defaultdict(set)
    for name, size in re.findall(r"/api/public/site-photos/([\w-]+)/(\d+)", html):
        copies[name].add(int(size))
    return [f"/api/public/site-photos/{name}/{min((size for size in sizes if size >= width), default=max(sizes))}"
            for name, sizes in copies.items()]


# The four loads. Each one runs in a process of its own, so that none waits for another.

def visit(ends):
    """How many pages and photos had each answer. A page without a photo is one that says that something went wrong."""
    pages, photos = Counter(), Counter()

    def one(number):
        address = f"203.0.113.{number + 1}"
        time.sleep(random.uniform(0, 2))
        with ThreadPoolExecutor(6) as browser:
            while time.time() < ends:
                properties = []
                for kind in ("home", "list", "property"):
                    if kind == "property" and not properties:
                        break
                    path = {"home": HOME, "list": f"{HOME}/imoveis"}.get(kind) or random.choice(properties)
                    status, content = ask(path, address)
                    html = content.decode(errors="replace")
                    shown = photos_of(html, 1920 if kind == "property" else 640)
                    pages[status if status != 200 or shown else f"{kind} without its photos"] += 1
                    properties = re.findall(rf"{HOME}/imoveis/[\w-]+", html)
                    photos.update(status for status, _ in browser.map(ask, shown, [address] * len(shown)))
                    time.sleep(random.uniform(1, 3))

    with ThreadPoolExecutor(VISITORS) as visitors:
        list(visitors.map(one, range(VISITORS)))
    return pages, photos


def read_slowly(path, caddy, ends):
    """At most half a kilobyte a second. Straight to Caddy: the proxy of Docker would take the whole photo for itself."""
    def start(address):
        connection = socket.socket()
        connection.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4096)
        connection.settimeout(10)
        try:
            connection.connect((caddy, 80))
            connection.sendall(f"GET {path} HTTP/1.1\r\nHost: localhost\r\nX-Forwarded-For: {address}\r\nConnection: close\r\n\r\n".encode())
            if connection.recv(12, socket.MSG_WAITALL).endswith(b" 200"):
                connection.setblocking(False)
                return connection
        except OSError:
            pass
        connection.close()
        return None

    def goes_on(connection):
        try:
            if connection.recv(512):
                return True
        except BlockingIOError:
            return True
        except OSError:
            pass
        connection.close()
        return False

    reading = {f"203.0.113.{200 + number}": [] for number in range(SLOW_ADDRESSES)}
    while time.time() < ends:
        for address, connections in reading.items():
            connections[:] = [connection for connection in connections if goes_on(connection)]
            while len(connections) < SLOW_EACH and time.time() < ends and (connection := start(address)):
                connections.append(connection)
        time.sleep(1)


def use_the_panel(ana, ends):
    """How long each reading took, in milliseconds."""
    taken = []
    while time.time() < ends:
        for path in PANEL:
            start = time.perf_counter()
            ana.ok("GET", path)
            taken.append((time.perf_counter() - start) * 1000)
            time.sleep(0.05)
    return taken


def p95(taken):
    return sorted(taken)[int(len(taken) * 0.95) - 1]


class Watched:
    """The memory of a container, as `docker stats` counts it: without the files that the system may drop."""

    def __init__(self, service):
        self.service, self.id, self.peak = service, container(service), 0
        self.pid, limit, self.started = self.inspect("{{.State.Pid}} {{.HostConfig.Memory}} {{.State.StartedAt}}").split()
        self.limit = int(limit)
        with open(f"/proc/{self.pid}/cgroup", encoding="utf-8") as file:
            self.folder = "/sys/fs/cgroup" + file.read().strip().split("::")[-1]

    def inspect(self, form):
        return shell("docker", "inspect", "-f", form, self.id).strip()

    def look(self):
        try:
            with open(f"{self.folder}/memory.current", encoding="utf-8") as now, open(f"{self.folder}/memory.stat", encoding="utf-8") as stat:
                files = re.search(r"^inactive_file (\d+)$", stat.read(), re.M)[1]
                self.peak = max(self.peak, int(now.read()) - int(files))
        except FileNotFoundError:
            pass  # it stopped, which is seen at the end

    def stopped(self):
        return self.inspect("{{.State.StartedAt}} {{.State.Running}}") != f"{self.started} true"


def photos_being_sent(pid):
    """Connections of the API with something to send that the other side does not take."""
    try:
        with open(f"/proc/{pid}/net/tcp", encoding="utf-8") as file:
            rows = [line.split() for line in file.readlines()[1:]]
    except FileNotFoundError:
        return 0  # it stopped, which is seen at the end
    return sum(row[1].endswith(":1F90") and row[4].split(":")[0] != "00000000" for row in rows)


def open_the_site(account):
    """What the broker does in the screens. The answer is the largest photo of the site."""
    ana = account.ana
    for step, data in {
        "identification": {"full_name": "Ana Inventada", "professional_name": "Ana Inventada", "document": {"type": "cpf", "value": new_cpf()}},
        "creci": {"number": "12345", "state": "GO", "type": "individual", "status": "active"},
        "contact": {"zip_code": "74000000", "street": "Rua Inventada", "number": "10", "district": "Centro", "city": "Goiânia", "state": "GO",
                    "phones": [], "social_links": []},
        "service-area": {"cities": ["Goiânia"], "neighborhoods": [], "specialties": []},
    }.items():
        ana.ok("PUT", f"/profile/{step}", {"version": 0, **data})
    ana.ok("PUT", "/profile/photo", raw=photo(1), headers={"Content-Type": "application/octet-stream"})
    ana.ok("PUT", "/site/address", {"address": ADDRESS, "version": ana.ok("GET", "/site")["version"]})
    ana.ok("PUT", "/site/form", {"version": 0, "is_active": True, "consent_text": "Autorizo o contato.", "policy_url": None})
    olga = ana.customer("Olga Inventada")
    for number, shades in enumerate(((0, 1, 2), (3, 4, 5), (6, 7, 8))):
        house = ana.property(olga, purpose="sale", street="Rua Inventada", number=str(number + 1), sale_price_cents=45_000_000)
        for shade in shades:
            account.send_photo(f"{house}/photos", shade)
        account.authorize(house, olga, "Ana Inventada", "autorizacao.pdf", pdf("autorizacao"))
        listing = f"/site/listings/{house.split('/')[-1]}"
        draft = ana.ok("GET", listing)
        ana.ok("PUT", listing, {
            "source_hash": draft["source_hash"], "version": draft["version"], "title": "Casa inventada", "description": "Uma casa inventada.",
            "photos": [{"photo_id": one["photo_id"]} for one in draft["photos"]], "is_checked": True})
    ana.ok("PUT", "/site/state", {"is_on": True, "version": ana.ok("GET", "/site")["version"]})

    status, content = ask(f"{HOME}/imoveis", "203.0.113.100")
    properties = set(re.findall(rf"{HOME}/imoveis/[\w-]+", content.decode()))
    expect((status, len(properties)), (200, 3), "anybody opens the site, with its three properties")
    photos = {path for page in properties for path in photos_of(ask(page, "203.0.113.100")[1].decode(), 1920)}
    sizes = {path: len(ask(path, "203.0.113.100")[1]) for path in photos}
    expect(len(sizes), 9, "and the nine photos")
    largest = max(sizes, key=sizes.get)
    print(f"MEASURED: the photos have {min(sizes.values()) // 1000} to {sizes[largest] // 1000} KB", flush=True)
    return largest


def main():
    rehearsal.prepare(["PROPERTIES_ENABLED"])
    rehearsal.turn("API_MEMORY_LIMIT", "3g")
    rehearsal.deploy()
    account = rehearsal.Account()
    ana = account.ana
    expect((ana.call("GET", "/site")[0], ana.ok("GET", "/me").get("site_enabled", False)), (404, False),
           "with nothing in the panel, an account out of the list has no site")
    rehearsal.turn("BROKER_SITES_WORKSPACES", ana.workspace)
    rehearsal.deploy()
    largest = open_the_site(account)

    watched = [Watched(service) for service in SERVICES]
    caddy = watched[-1].inspect("{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}")
    ana.ok("POST", "/sessions/refresh")
    with ProcessPoolExecutor(3) as loads:
        alone = p95(loads.submit(use_the_panel, ana, time.time() + ALONE).result())
        print(f"\n=== {VISITORS} visitors, and {SLOW_ADDRESSES * SLOW_EACH} connections that hardly read", flush=True)
        ends, held = time.time() + TOGETHER, 0
        slow = loads.submit(read_slowly, largest, caddy, ends)
        visitors, panel = loads.submit(visit, ends), loads.submit(use_the_panel, ana, ends)
        while not (slow.done() and visitors.done() and panel.done()):
            for one in watched:
                one.look()
            held = max(held, photos_being_sent(watched[0].pid))
            time.sleep(0.5)
        slow.result()
        (pages, photos), together = visitors.result(), p95(panel.result())

    limit = max(PANEL_GOAL_MS, 2 * alone)
    print(f"MEASURED: panel in p95: {alone:.0f} ms alone, {together:.0f} ms with the visitors")
    for one in watched:
        print(f"MEASURED: {one.service} used up to {one.peak >> 20} MB of {one.limit >> 20} MB")
    print(f"MEASURED: up to {held} photos at once waiting for who does not read. Pages: {dict(pages)}. Photos: {dict(photos)}", flush=True)
    expect([one.service for one in watched if one.stopped()], [], "no container stopped")
    expect_that(held > 40, "more connections waited than the places of the pages, so the slow ones were really tried")
    expect_that(pages[200] >= VISITORS * 10 and photos[200] > pages[200], "the visitors opened pages and photos all the time")
    expect(set(pages), {200}, "every page opened, with its photos")
    expect_that(0 < watched[0].peak <= ROOM * watched[0].limit, "the API stays under 80% of its memory limit")
    expect_that(together <= limit, f"the panel answers in up to {limit:.0f} ms in p95")

    print("\n=== The emergency stop", flush=True)
    rehearsal.turn("BROKER_SITES_ENABLED", "false")
    rehearsal.deploy()
    found = [ask(path, "203.0.113.100")[0] for path in (HOME, f"{HOME}/imoveis", largest)]
    expect((found, ana.call("GET", "/site")[0]), ([404] * 3, 404), "with BROKER_SITES_ENABLED=false the site is gone, and so is its panel")


if __name__ == "__main__":
    main()
