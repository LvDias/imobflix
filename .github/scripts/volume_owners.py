"""Refuses a pull request that takes a named volume of production from its service: volume_owners.py <base> <head>.

The two are folders of the repository. A deploy does not remove the container of a service that is gone, so the old
and the new one would run on the same volume, and two databases on one volume bring each other down. With another
project or volume name, the service would start with an empty volume.
"""
import json
import os
import subprocess
import sys

FILE = "deploy/compose.prod.yml"
TWICE = "A deploy does not remove the old container, and two services on the same database volume bring each other down."
EMPTY = "The service would start with an empty volume, and the data would stay in the old one."


def read(folder):
    """The name of the project and, for each service, the volume in each path, as Docker names it."""
    path = os.path.join(folder, FILE)
    if not os.path.exists(path):
        return None, {}
    command = ["docker", "compose", "-f", path, "--profile", "*", "config"]
    command += ["--no-interpolate", "--no-env-resolution", "--format", "json"]
    env = {name: value for name, value in os.environ.items() if name != "COMPOSE_PROJECT_NAME"}
    done = subprocess.run(command, capture_output=True, text=True, env=env)
    if done.returncode:
        sys.exit(done.stderr)
    config = json.loads(done.stdout)
    names = {key: volume["name"] for key, volume in config.get("volumes", {}).items()}
    services = {}
    for service, content in config["services"].items():
        services[service] = {
            mount["target"]: names.get(mount["source"], mount["source"])
            for mount in content.get("volumes") or []
            if mount["type"] == "volume" and mount.get("source")
        }
    return config["name"], services


def owners(services):
    used = {}
    for service, mounts in services.items():
        for volume in mounts.values():
            used.setdefault(volume, set()).add(service)
    return used


def problems(base, head):
    (old_project, old_services), (project, services) = read(base), read(head)
    if old_project and project and old_project != project:
        return [f"the project {old_project} was renamed to {project}. {EMPTY}"]
    before, after = owners(old_services), owners(services)
    found, passed = [], set()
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
        mounts = services[service]
        for path, volume in sorted(old_services[service].items()):
            other = mounts.get(path, volume if volume in mounts.values() else None)
            if other != volume and volume not in passed:
                now = f"has the volume {other} instead of {volume}" if other else f"no longer has the volume {volume}"
                found.append(f"service {service} {now} in {path}. {EMPTY}")
    return found


if __name__ == "__main__":
    found = problems(*sys.argv[1:])
    for problem in found:
        print(f"::error file={FILE}::{problem}")
    if found:
        sys.exit("Keep the names as they are, or agree on a manual change in the server before this merge.")
