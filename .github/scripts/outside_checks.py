"""What anyone can see of the site from outside, as in section 4 of docs/ops/deploy.md: python3 .github/scripts/outside_checks.py

SITE and FILES are the two addresses. The log of the workflow is public, and GitHub only hides a secret written in full:
what the site sent, or the text of an error, is never printed. Only the code of the answer, or the kind of the error.
"""
import os
import re
import sys
from http.client import HTTPConnection, HTTPSConnection
from urllib.parse import urlsplit


def ask(origin, path, method="GET"):
    """The code, or why there is none, and the headers. It never follows a redirect."""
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
    except Exception as error:
        return f"no answer, {type(error).__name__}", {}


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
        ("The sign-in page answers 200", page == 200, page),
        ("The sign-in page asks for https", "strict-transport-security" in headers, "no header"),
        ("Its policy has a nonce, another one on each call", all(nonces) and nonces[0] != nonces[1], "none, or repeated"),
        ("Its policy has the address of the files", files in re.split("[ ;]+", policy), "another one, or none"),
        ("The API answers 200", api == 200, api),
        ("The policy of the API allows nothing", api_policy == "default-src 'none'; frame-ancestors 'none'", "another one, or none"),
        ("The webhook is closed, 404", webhook == 404, webhook),
        ("The files are closed, 403", bucket == 403, bucket),
        ("The administration of the files is closed, 404", administration == 404, administration),
    ]


def main():
    site, files = (os.environ.get(name, "").strip().rstrip("/") for name in ("SITE", "FILES"))
    if not site or not files:
        sys.exit("::error::SITE_ORIGIN or FILES_ORIGIN is not set: nothing was checked. See docs/ops/deploy.md, section 4.")
    results = checks(site, files)
    for name, passed, found in results:
        print(f"ok: {name}" if passed else f"::error::NOT ok: {name}. It came: {found}")
    sys.exit(not all(passed for _, passed, _ in results))


if __name__ == "__main__":
    main()
