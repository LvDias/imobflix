"""Which side of the CI a pull request needs: changed files on stdin, `backend=` and `frontend=` on stdout.

A side is skipped only when every file is known not to touch it. Anything else runs everything.
"""
import os
import re
import subprocess
import sys


def git(*args):
    done = subprocess.run(["git", *args], capture_output=True, text=True)
    if done.returncode > 1:  # 1 is a grep that found nothing
        sys.exit(done.stderr)
    return done.stdout


def read_by_the_server():
    """The files that the code of the server includes, or None when one of the paths cannot be read here."""
    files = {"frontend/openapi.json"}  # compared with the code in backend-tests (app)
    for source in git("grep", "-lE", r"include(_str|_bytes)?!", "--", "backend/*.rs").splitlines():
        with open(source, encoding="utf-8") as code:
            text = code.read()
        paths = re.findall(r'include(?:_str|_bytes)?!\s*\(\s*"([^"]+)"', text)
        if len(paths) != len(re.findall(r"include(?:_str|_bytes)?!", text)):
            return None
        files.update(os.path.normpath(os.path.join(os.path.dirname(source), path)) for path in paths)
    return files


def sides(changed):
    included = read_by_the_server()
    # The simulated E2E and the unit tests of the screens stay inside frontend/; e2e-stack is not in this CI.
    leaves_frontend = git("grep", "-lE", r"\.\./(backend|docs|deploy)", "--", "frontend", ":!frontend/e2e-stack")
    if not changed or included is None or leaves_frontend:
        return True, True
    backend = frontend = False
    for file in changed:
        docs = file.startswith(("docs/", ".claude/")) or file in ("README.md", "CLAUDE.md")
        unknown = not docs and not file.startswith(("backend/", "frontend/"))
        backend |= unknown or file.startswith("backend/") or file in included
        frontend |= unknown or file.startswith("frontend/")
    return backend, frontend


if __name__ == "__main__":
    backend, frontend = sides(sys.stdin.read().splitlines())
    print(f"backend={str(backend).lower()}\nfrontend={str(frontend).lower()}")
