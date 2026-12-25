"""Refuses a pull request that takes a named volume of production from its service: volume_owners.py <base> <head>.

The two are folders of the repository. A deploy does not remove the container of a service that is gone, so the old
and the new one would run on the same volume, and two databases on one volume bring each other down. With another
project or volume name, the service would start with an empty volume. Only one start from empty is let through: START, whole.

Limit: it does not compare the `profiles` of a database, nor the `driver_opts` and the `subpath` of a volume.
"""
import json
import os
import subprocess
import sys

FILE = "deploy/compose.prod.yml"
TWICE = "A deploy does not remove the old container, and two services on the same database volume bring each other down."
# The database without its files, or the files without their database, would not do.
START = {"postgres-data-2": "postgres-data-3", "rustfs-data-2": "rustfs-data-3"}
EMPTY = "The service would start with an empty volume, and the data would stay in the old one."


def read(folder):
    """The name of the project, for each service the volume in each path, and what is never allowed."""
    command = ["docker", "compose", "-f", os.path.join(folder, FILE), "--profile", "*", "config"]
    command += ["--no-interpolate", "--no-env-resolution", "--format", "json"]
    env = {name: value for name, value in os.environ.items() if name != "COMPOSE_PROJECT_NAME"}
    done = subprocess.run(command, capture_output=True, text=True, env=env)
    if done.returncode:
        sys.exit(done.stderr)
    config = json.loads(done.stdout)
    names = {key: volume["name"] for key, volume in config.get("volumes", {}).items()}
    services, refused = {}, []
    for service, content in config["services"].items():
        services[service] = {
            mount["target"]: names.get(mount["source"], mount["source"])
            for mount in content.get("volumes") or []
            if mount["type"] == "volume" and mount.get("source")
        }
        if content.get("volumes_from"):
            refused.append(f"service {service} has volumes_from, which hides the volumes it uses. Write them out.")
        # A variable is not resolved here, so it could be any number.
        counts = [content.get("scale"), (content.get("deploy") or {}).get("replicas")]
        if services[service] and any(str(count) not in ("None", "0", "1") for count in counts):
            refused.append(f"service {service} has a volume and may run more than once: the copies would use the same volume.")
    return config["name"], services, refused


def owners(services):
    used = {}
    for service, mounts in services.items():
        for volume in mounts.values():
            used.setdefault(volume, set()).add(service)
    return used


def problems(base, head):
    missing = [side for side, folder in (("base", base), ("head", head)) if not os.path.exists(f"{folder}/{FILE}")]
    if missing:
        return [f"{FILE} is missing in the {' and the '.join(missing)}, so nothing was compared."]
    (old_project, old_services, _), (project, services, found) = read(base), read(head)
    if old_project != project:
        return [f"the project {old_project} was renamed to {project}. {EMPTY}"]
    before, after = owners(old_services), owners(services)
    passed, moved = set(), {
        (volume, services[service].get(path))
        for service in old_services.keys() & services.keys()
        for path, volume in old_services[service].items()
    }
    is_start = {(old, new) for old, new in moved if old != new} == {(f"{project}_{old}", f"{project}_{new}") for old, new in START.items()}
    for volume in sorted(before.keys() | after.keys()):
        old, new = before.get(volume, set()), after.get(volume, set())
        gone = sorted(old - services.keys())
        for service in gone:
            found.append(f"service {service}, which uses the volume {volume}, was renamed or removed. {TWICE}")
        if new - old and not gone and (old or len(new) > 1):
            users = ", ".join(sorted(old | new))
            found.append(f"volume {volume} would pass between services or be shared: {users}. {TWICE}")
            passed.add(volume)
    for service in sorted(old_services.keys() & services.keys()):
        for path, volume in sorted(old_services[service].items()):
            other = services[service].get(path)
            if other != volume and volume not in passed and not is_start:
                now = f"has the volume {other} instead of {volume}" if other else f"no longer has the volume {volume}"
                found.append(f"service {service} {now} in {path}. {EMPTY}")
    return found


if __name__ == "__main__":
    found = problems(*sys.argv[1:])
    for problem in found:
        print(f"::error file={FILE}::{problem}")
    if found:
        sys.exit("Keep the services and volumes as they are, or agree on a manual change in the server first.")
