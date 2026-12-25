"""Run from the root of the repository: python3 -B .github/scripts/volume_owners_test.py"""
import os
import tempfile

from volume_owners import EMPTY, FILE, TWICE, problems

BASE = """
name: site
x-database: &database
  image: postgres
  environment: {PASSWORD: "${PASSWORD:?}"}
  volumes: ["data:/var/lib/postgresql", "./roles.sh:/roles.sh:ro"]
services:
  database: *database
  web: {image: web, tmpfs: [/tmp]}
volumes: {data: }
"""
COMMON = "services: {common: {image: postgres, volumes: ['data:/data']}}\nvolumes: {data: }\n"
EXTENDS = "{extends: {file: common.yml, service: common}}"


TWO = """
name: site
services:
  database: {image: postgres, volumes: ["postgres-data-2:/var/lib/postgresql"]}
  files: {image: files, volumes: ["rustfs-data-2:/data"]}
  other: {image: other, volumes: ["other-data-2:/data"]}
volumes: {postgres-data-2: , rustfs-data-2: , other-data-2: }
"""


def write(folder, content):
    os.makedirs(os.path.join(folder, "deploy"))
    for name, text in [(FILE, content), ("deploy/common.yml", COMMON)]:
        if text is not None:
            with open(os.path.join(folder, name), "w", encoding="utf-8") as file:
                file.write(text)


def changed(old, new):
    assert old in BASE, old
    return BASE.replace(old, new)


STARTED = TWO.replace("postgres-data-2", "postgres-data-3").replace("rustfs-data-2", "rustfs-data-3")
MOVED = "service {} has the volume site_{} instead of site_{} in {}. " + EMPTY
DATABASE = MOVED.format("database", "postgres-data-3", "postgres-data-2", "/var/lib/postgresql")
GONE = [f"service database, which uses the volume site_data, was renamed or removed. {TWICE}"]
SHARED = [f"volume site_data would pass between services or be shared: database, web. {TWICE}"]
MANY = ["service database has a volume and may run more than once: the copies would use the same volume."]

for case, base, head, expected in [
    ("nothing changed", BASE, BASE, []),
    ("renamed", BASE, changed("  database: *database", "  postgres: *database"), GONE),
    ("removed", BASE, changed("  database: *database\n", ""), GONE),
    ("the file was removed", BASE, None, [f"{FILE} is missing in the head, so nothing was compared."]),
    ("the base has no file", None, BASE, [f"{FILE} is missing in the base, so nothing was compared."]),
    (
        "volumes_from",
        BASE,
        changed("tmpfs: [/tmp]", "volumes_from: [database]"),
        ["service web has volumes_from, which hides the volumes it uses. Write them out."],
    ),
    ("scale", BASE, changed("  image: postgres", "  scale: 2\n  image: postgres"), MANY),
    ("replicas", BASE, changed("  image: postgres", "  deploy: {replicas: 2}\n  image: postgres"), MANY),
    ("one replica", BASE, changed("  image: postgres", "  deploy: {replicas: 1}\n  image: postgres"), []),
    ("many without a volume", BASE, changed("image: web", "image: web, scale: 2"), []),
    ("shared", BASE, changed("tmpfs: [/tmp]", "volumes: ['data:/data']"), SHARED),
    ("shared by an anchor", BASE, changed("{image: web, tmpfs: [/tmp]}", "*database"), SHARED),
    ("shared by extends", BASE, changed("{image: web, tmpfs: [/tmp]}", EXTENDS), SHARED),
    ("shared behind a profile", BASE, changed("tmpfs: [/tmp]", "profiles: [a], volumes: ['data:/data']"), SHARED),
    (
        "shared by another key with the same name",
        BASE,
        BASE.replace("{data: }", "{data: {name: site_data}, other: {name: site_data}}").replace(
            "tmpfs: [/tmp]", "volumes: ['other:/data']"
        ),
        SHARED,
    ),
    (
        "passed to another service",
        BASE,
        changed("  database: *database", "  database: {image: postgres}").replace(
            "tmpfs: [/tmp]", "volumes: ['data:/data']"
        ),
        SHARED,
    ),
    (
        "the project was renamed",
        BASE,
        changed("name: site", "name: other"),
        [f"the project site was renamed to other. {EMPTY}"],
    ),
    (
        "another volume in the same path",
        BASE,
        changed("data:/var", "new:/var").replace("{data: }", "{new: }"),
        [f"service database has the volume site_new instead of site_data in /var/lib/postgresql. {EMPTY}"],
    ),
    (
        "the name of the volume changed",
        BASE,
        changed("{data: }", "{data: {name: data}}"),
        [f"service database has the volume data instead of site_data in /var/lib/postgresql. {EMPTY}"],
    ),
    (
        "no longer mounted",
        BASE,
        changed('"data:/var/lib/postgresql", ', ""),
        [f"service database no longer has the volume site_data in /var/lib/postgresql. {EMPTY}"],
    ),
    (
        "the same volume in another path",
        BASE,
        changed("data:/var/lib/postgresql", "data:/data"),
        [f"service database no longer has the volume site_data in /var/lib/postgresql. {EMPTY}"],
    ),
    (
        "a new volume in a new path",
        BASE,
        changed('"data:/var/lib/postgresql"', '"data:/var/lib/postgresql", "logs:/logs"').replace(
            "{data: }", "{data: , logs: }"
        ),
        [],
    ),
    (
        "a new service with a new volume",
        BASE,
        changed("  web:", "  cache: {image: cache, volumes: ['cache:/data']}\n  web:").replace(
            "{data: }", "{data: , cache: }"
        ),
        [],
    ),
    ("the start from empty", TWO, STARTED, []),
    ("only the database starts from empty", TWO, TWO.replace("postgres-data-2", "postgres-data-3"), [DATABASE]),
    (
        "one more starts from empty",
        TWO,
        STARTED.replace("other-data-2", "other-data-3"),
        [
            DATABASE,
            MOVED.format("files", "rustfs-data-3", "rustfs-data-2", "/data"),
            MOVED.format("other", "other-data-3", "other-data-2", "/data"),
        ],
    ),
    (
        "back to the volumes of before",
        STARTED,
        TWO,
        [
            MOVED.format("database", "postgres-data-2", "postgres-data-3", "/var/lib/postgresql"),
            MOVED.format("files", "rustfs-data-2", "rustfs-data-3", "/data"),
        ],
    ),
    ("a change without volumes", BASE, changed("image: web", "image: other"), []),
    ("a service without volumes was renamed", BASE, changed("  web:", "  site:"), []),
]:
    with tempfile.TemporaryDirectory() as folder:
        sides = [os.path.join(folder, side) for side in ("base", "head")]
        for side, content in zip(sides, (base, head)):
            write(side, content)
        found = problems(*sides)
        assert found == expected, (case, found, expected)

print("volume_owners.py: every case is right")
