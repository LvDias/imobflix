"""Run from the root of the repository: python3 -B .github/scripts/changes_test.py"""
import os
import subprocess
import tempfile

from changes import read_by_the_server, sides

BOTH, SERVER, SCREENS, NONE = (True, True), (True, False), (False, True), (False, False)
YEAR = "docs/product/phase-3-year/entries.csv"

for changed, expected in [
    (["docs/ops/next-deploy.md", "CLAUDE.md"], NONE),
    (["frontend/app/layout.tsx", "docs/ops/next-deploy.md"], SCREENS),
    (["backend/app/src/main.rs", "docs/ops/next-deploy.md"], SERVER),
    (["backend/app/src/main.rs", "frontend/app/layout.tsx"], BOTH),
    # A test of the server reads these.
    ([YEAR], SERVER),
    (["frontend/lib/legal.ts"], BOTH),
    (["frontend/openapi.json"], BOTH),
    # In doubt, everything.
    ([".github/workflows/ci.yml"], BOTH),
    (["deploy/compose.prod.yml"], BOTH),
    ([".env.example"], BOTH),
    (["docs/ops/next-deploy.md", "a-new-folder/file"], BOTH),
    ([], BOTH),
]:
    assert sides(changed) == expected, (changed, sides(changed), expected)

for file in read_by_the_server():
    assert sides([file])[0], file

docs = ["docs/a.md"]
for path, code, expected in [
    ("backend/a/src/lib.rs", 'const A: &str = include_str!(\n    "../../../docs/a.md"\n);', SERVER),
    ("backend/a/src/lib.rs", 'const A: &str = include_str!("../../../docs/b.md");', NONE),
    ("backend/a/src/lib.rs", 'const A: &str = include_str!(concat!("../../../docs/", "a.md"));', BOTH),
    ("frontend/lib/a.test.ts", 'readFileSync("../docs/a.md")', BOTH),
    ("frontend/e2e-stack/a.ts", 'readFileSync("../docs/a.md")', NONE),
]:
    home = os.getcwd()
    with tempfile.TemporaryDirectory() as folder:
        os.chdir(folder)
        os.makedirs(os.path.dirname(path))
        with open(path, "w", encoding="utf-8") as file:
            file.write(code)
        subprocess.run("git init -q && git add -A", shell=True, check=True)
        assert sides(docs) == expected, (code, sides(docs), expected)
        os.chdir(home)

print("changes.py: every case is right")
