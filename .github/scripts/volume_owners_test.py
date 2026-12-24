"""Run from the root of the repository: python3 -B .github/scripts/volume_owners_test.py"""
import os
import tempfile

from volume_owners import FILE, problems

BASE = """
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


def write(folder, content):
    os.makedirs(os.path.join(folder, "deploy"))
    for name, text in [(FILE, content), ("deploy/common.yml", COMMON)]:
        if text is not None:
            with open(os.path.join(folder, name), "w", encoding="utf-8") as file:
                file.write(text)


def changed(old, new):
    assert old in BASE, old
    return BASE.replace(old, new)


GONE = ["service database, which uses the volume data, was renamed or removed."]
SHARED = ["volume data would pass between services or be shared: database, web."]

for case, base, head, expected in [
    ("nothing changed", BASE, BASE, []),
    ("renamed", BASE, changed("  database: *database", "  postgres: *database"), GONE),
    ("removed", BASE, changed("  database: *database\n", ""), GONE),
    ("the file was removed", BASE, None, GONE),
    ("shared", BASE, changed("tmpfs: [/tmp]", "volumes: ['data:/data']"), SHARED),
    ("shared by an anchor", BASE, changed("{image: web, tmpfs: [/tmp]}", "*database"), SHARED),
    ("shared by extends", BASE, changed("{image: web, tmpfs: [/tmp]}", EXTENDS), SHARED),
    ("shared behind a profile", BASE, changed("tmpfs: [/tmp]", "profiles: [a], volumes: ['data:/data']"), SHARED),
    (
        "shared by another key with the same name",
        BASE.replace("{data: }", "{data: {name: data}}"),
        BASE.replace("{data: }", "{data: {name: data}, other: {name: data}}").replace(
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
        "a new service with a new volume",
        BASE,
        changed("  web:", "  cache: {image: cache, volumes: ['cache:/data']}\n  web:").replace(
            "{data: }", "{data: , cache: }"
        ),
        [],
    ),
    ("a change without volumes", BASE, changed("image: web", "image: other"), []),
    ("a service without volumes was renamed", BASE, changed("  web:", "  site:"), []),
    ("the base has no file", None, BASE, []),
]:
    with tempfile.TemporaryDirectory() as folder:
        sides = [os.path.join(folder, side) for side in ("base", "head")]
        for side, content in zip(sides, (base, head)):
            write(side, content)
        found = problems(*sides)
        assert found == expected, (case, found, expected)

print("volume_owners.py: every case is right")
