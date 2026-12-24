"""Copies the logs to safe/ without secrets, because the log of a public repository is public."""
import json, os, pathlib, re, sys

SHAPES = [r"eyJ[\w-]+\.[\w-]+\.[\w-]+", r"(?i)(?<=token=)[^\s\"'&]+", r"(?i)(?<=cookie: )[^\n]+", r"Senha-longa-\d+!\d*", r"[A-Za-z0-9_-]{40,}"]

def known(folder):
    env = [line.split("=", 1) for line in (folder / "env").read_text().splitlines() if "=" in line] if (folder / "env").exists() else []
    values = [v for k, v in env if re.search("KEY|PASSWORD|SECRET|TOKEN", k)]
    if (folder / "state.json").exists():
        for person in json.loads((folder / "state.json").read_text()).values():
            if isinstance(person, dict): values += [person.get("password", ""), *person.get("cookies", {}).values()]
    return sorted({v for v in values if len(v) >= 8}, key=len, reverse=True)

def clean(text, values):
    for value in values: text = text.replace(value, "[redacted]")
    for shape in SHAPES: text = re.sub(shape, "[redacted]", text)
    return text

if __name__ == "__main__":
    sample = clean('x eyJhbGci.abc-1.d_e t #token=abc123 {"p":"Senha-longa-123!1"} ' + "a1" * 32 + " my-secret-1 users 7", ["my-secret-1"])
    assert sample == 'x [redacted] t #token=[redacted] {"p":"[redacted]"} [redacted] [redacted] users 7', sample
    folder = pathlib.Path(sys.argv[1]); safe = folder / "safe"; safe.mkdir(parents=True, exist_ok=True); values = known(folder)
    for log in [*folder.glob("*.log"), *folder.glob("logs/*.log")]:
        (safe / log.name).write_text(clean(log.read_text(errors="replace"), values))
