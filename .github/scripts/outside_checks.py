"""What anyone can see of the site from outside, as in section 4 of docs/ops/deploy.md: python3 .github/scripts/outside_checks.py

SITE and FILES are the two addresses. The log of the workflow is public, and GitHub only hides a secret written in full:
it only says what passed and what did not, never what the site sent nor why there was no answer. The commands of the guide do.
"""
import os
import re
import sys
from http.client import HTTPConnection, HTTPSConnection
from urllib.parse import urlsplit


def ask(origin, path, method="GET"):
    """The code, or None without an answer, and the headers. It never follows a redirect."""
    try:
        address = urlsplit(origin)
        kind = {"https": HTTPSConnection, "http": HTTPConnection}[address.scheme]
        connection = kind(address.hostname, address.port, timeout=20)
        try:
            connection.request(method, path)
            answer = connection.getresponse()
            return answer.status, answer.headers
        finally:
            connection.close()
    except Exception:
        return None, {}


def checks(site, files):
    page, headers = ask(site, "/entrar")
    policy = headers.get("content-security-policy", "")
    again = ask(site, "/entrar")[1].get("content-security-policy", "")
    nonces = [re.findall(r"'nonce-([^']+)'", text) for text in (policy, again)]
    api, api_headers = ask(site, "/api/health")
    api_policy = api_headers.get("content-security-policy")
    webhook = ask(site, "/api/webhooks/evolution", "POST")[0]
    bucket = ask(files, "/imobflix-private/")[0]
    administration = ask(files, "/rustfs/admin/v3/info")[0]
    return [
        ("The sign-in page answers 200", page == 200),
        ("The sign-in page asks for https", "strict-transport-security" in headers),
        ("Its policy has a nonce, another one on each call", all(nonces) and nonces[0] != nonces[1]),
        ("Its policy has the address of the files", files in re.split("[ ;]+", policy)),
        ("The API answers 200", api == 200),
        ("The policy of the API allows nothing", api_policy == "default-src 'none'; frame-ancestors 'none'"),
        ("The webhook is closed, 404", webhook == 404),
        ("The files are closed, 403", bucket == 403),
        ("The administration of the files is closed, 404", administration == 404),
    ]


def main():
    site, files = (os.environ.get(name, "").strip().rstrip("/") for name in ("SITE", "FILES"))
    if not site or not files:
        sys.exit("::error::SITE_ORIGIN or FILES_ORIGIN is not set: nothing was checked. See docs/ops/deploy.md, section 4.")
    results = checks(site, files)
    for name, passed in results:
        print(f"ok: {name}" if passed else f"::error::NOT ok: {name}")
    sys.exit(not all(passed for _, passed in results))


if __name__ == "__main__":
    main()
