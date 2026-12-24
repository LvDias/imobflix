"""Refuses a pull request that takes a named volume of production from its service: volume_owners.py <base> <head>.

The two are folders of the repository. A deploy does not remove the container of a service that is gone, so the old
and the new one would run on the same volume, and two databases on one volume bring each other down.
"""
import json
import os
import subprocess
import sys

FILE = "deploy/compose.prod.yml"


def owners(folder):
    """The services that use each named volume, and all the services. Compose itself resolves anchors and extends."""
    path = os.path.join(folder, FILE)
    if not os.path.exists(path):
        return {}, set()
    # One project name for both sides, so that only an explicit name of a volume makes a difference.
    command = ["docker", "compose", "-p", "compared", "-f", path, "--profile", "*", "config"]
    command += ["--no-interpolate", "--no-env-resolution", "--format", "json"]
    done = subprocess.run(command, capture_output=True, text=True)
    if done.returncode:
        sys.exit(done.stderr)
    config = json.loads(done.stdout)
    used = {}
    for service, content in config["services"].items():
        for mount in content.get("volumes") or []:
            if mount["type"] == "volume" and mount.get("source"):
                name = config["volumes"][mount["source"]]["name"].removeprefix("compared_")
                used.setdefault(name, set()).add(service)
    return used, set(config["services"])


def problems(base, head):
    before, _ = owners(base)
    after, services = owners(head)
    found = []
    for volume in sorted(before.keys() | after.keys()):
        old, new = before.get(volume, set()), after.get(volume, set())
        gone = sorted(old - services)
        for service in gone:
            found.append(f"service {service}, which uses the volume {volume}, was renamed or removed.")
        added = sorted(new - old)
        if added and not gone and (old or len(new) > 1):
            users = ", ".join(sorted(old | new))
            found.append(f"volume {volume} would pass between services or be shared: {users}.")
    return found


if __name__ == "__main__":
    found = problems(*sys.argv[1:])
    for problem in found:
        print(f"::error file={FILE}::{problem}")
    if found:
        sys.exit(
            "A deploy does not remove the old container, and two services on the same database volume bring each "
            "other down.\nKeep the service and its volume as they are, or agree on a manual cleanup of the server "
            "before this merge."
        )
