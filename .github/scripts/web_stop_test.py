"""Run from the root of the repository, after `make e2e-stack-up`: python3 -B .github/scripts/web_stop_test.py

Stops the container of the site while people open pages through Caddy, as a deploy does. It must end by itself, before
Docker kills it. The site stays stopped: `make e2e-stack-up` starts it again.
"""
import subprocess
import threading
import time
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection

VISITORS = 40
LIMIT = 4
OUT = {502, 504}
ENDED_BY_ITSELF = "143"


def docker(*args):
    return subprocess.run(["docker", *args], stdout=subprocess.PIPE, text=True, check=True).stdout.strip()


def container(service):
    return docker("ps", "--quiet", "--filter", "label=com.docker.compose.project=imobflix-e2e",
                  "--filter", f"label=com.docker.compose.service={service}")


def open_pages(port, stopped):
    """Until the site is out. The answers of one visitor: a page cut in the middle raises an error."""
    statuses = []
    while not stopped.is_set() and not OUT & set(statuses):
        connection = HTTPConnection("127.0.0.1", port, timeout=30)
        try:
            connection.request("GET", "/entrar")
            answer = connection.getresponse()
            answer.read()
            statuses.append(answer.status)
        finally:
            connection.close()
    return statuses


web = container("web")
port = int(docker("port", container("caddy"), "80/tcp").split()[0].rsplit(":", 1)[1])
stopped = threading.Event()
with ThreadPoolExecutor(VISITORS) as pool:
    visitors = [pool.submit(open_pages, port, stopped) for _ in range(VISITORS)]
    time.sleep(3)
    start = time.monotonic()
    try:
        docker("stop", web)
    finally:
        stopped.set()
    seconds = time.monotonic() - start
statuses = Counter(status for visitor in visitors for status in visitor.result())
code = docker("inspect", "--format", "{{.State.ExitCode}}", web)
print(f"The site stopped in {seconds:.1f} s, with exit code {code}. Answers: {dict(statuses)}")
assert statuses[200] >= VISITORS and set(statuses) <= {200} | OUT, "the pages did not open before the stop"
assert code == ENDED_BY_ITSELF, "Docker killed the site: something held its stop"
assert seconds < LIMIT, f"the site took more than {LIMIT} s to stop"
