#!/usr/bin/env python3
"""Make a new Chrome Web Store refresh token and store it as the CHROME_REFRESH_TOKEN secret.

Signs in with Google in the browser (OAuth with PKCE, the answer comes back to this computer on
http://127.0.0.1:PORT), checks the new token can read the extension, then hands it to
`gh secret set` on stdin. The token is never printed or written to a file.

Before running it: in Google Cloud, APIs & Services, OAuth consent screen, the app must be
"In production". A token made while it is "Testing" stops working after 7 days.
Google may warn the app isn't verified: Advanced, then Go to the app (it is your own app).

The OAuth client (CHROME_CLIENT_ID) should be a "Desktop app". A "Web application" client needs
http://127.0.0.1:8765 (or your --port) added to its authorized redirect URIs, with no trailing slash.

Run: python3 -P dev/chrome-token.py [--port 8765] [--repo owner/name] [--no-save]
It asks for the client ID and secret unless CHROME_CLIENT_ID / CHROME_CLIENT_SECRET are set, and
reads the extension ID from CHROME_EXTENSION_ID or the GitHub secret's usual value.
"""
import argparse
import base64
import getpass
import hashlib
import http.server
import json
import os
import secrets
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request
import webbrowser

SCOPE = "https://www.googleapis.com/auth/chromewebstore"
AUTH_URL = "https://accounts.google.com/o/oauth2/v2/auth"
TOKEN_URL = "https://oauth2.googleapis.com/token"
# The Streamerz TikTok extension's Chrome Web Store item.
DEFAULT_EXTENSION_ID = "anckdakmhognoancpeefjlgicihplcjc"


def auth_url(client_id: str, redirect: str, state: str, challenge: str) -> str:
    return AUTH_URL + "?" + urllib.parse.urlencode({
        "client_id": client_id,
        "redirect_uri": redirect,
        "response_type": "code",
        "scope": SCOPE,
        # A refresh token, and a new one even if this account agreed before.
        "access_type": "offline",
        "prompt": "consent",
        "state": state,
        "code_challenge": challenge,
        "code_challenge_method": "S256",
    })


def wait_for_code(port: int, state: str) -> str:
    """Serves one request on 127.0.0.1:port: Google's redirect with the code (or the refusal)."""
    result = {}

    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            query = urllib.parse.parse_qs(urllib.parse.urlparse(self.path).query)
            if query.get("state", [""])[0] != state:
                result["error"] = "the answer did not match this sign-in (state)"
            elif "error" in query:
                result["error"] = query["error"][0]
            else:
                result["code"] = query.get("code", [""])[0]
            done = "code" in result and result["code"]
            self.send_response(200)
            self.send_header("Content-Type", "text/plain; charset=utf-8")
            self.end_headers()
            self.wfile.write(("Done, you can close this tab." if done else "Sign-in failed, see the terminal.").encode())

        def log_message(self, *_):  # nothing from the request (it has the code) reaches the terminal
            pass

    with http.server.HTTPServer(("127.0.0.1", port), Handler) as server:
        server.timeout = 300
        server.handle_request()
    if not result.get("code"):
        raise SystemExit(f"Sign-in failed: {result.get('error', 'no answer within 5 minutes')}")
    return result["code"]


def post(url: str, fields: dict) -> dict:
    req = urllib.request.Request(url, data=urllib.parse.urlencode(fields).encode())
    try:
        with urllib.request.urlopen(req, timeout=60) as resp:
            return json.loads(resp.read())
    except urllib.error.HTTPError as err:
        body = err.read(300).decode("utf-8", errors="replace")
        raise SystemExit(f"Google refused the request: HTTP {err.code} {body}")


def can_read_item(client_id: str, client_secret: str, refresh_token: str, extension_id: str) -> str:
    """Checks the refresh token the way the publish workflow uses it; returns the upload state."""
    access = post(TOKEN_URL, {"client_id": client_id, "client_secret": client_secret,
                              "refresh_token": refresh_token, "grant_type": "refresh_token"})["access_token"]
    req = urllib.request.Request(
        f"https://www.googleapis.com/chromewebstore/v1.1/items/{extension_id}?projection=DRAFT",
        headers={"Authorization": f"Bearer {access}", "x-goog-api-version": "2"})
    try:
        with urllib.request.urlopen(req, timeout=60) as resp:
            return json.loads(resp.read()).get("uploadState", "unknown")
    except urllib.error.HTTPError as err:
        body = err.read(300).decode("utf-8", errors="replace")
        raise SystemExit(f"The token works but can't read item {extension_id}: HTTP {err.code} {body}")


def save_secret(repo: str, value: str):
    """gh reads the value from stdin, so it never appears in a process list."""
    subprocess.run(["gh", "secret", "set", "CHROME_REFRESH_TOKEN", "--repo", repo], input=value, text=True, check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--repo", help="GitHub repository for the secret (default: this checkout's)")
    parser.add_argument("--no-save", action="store_true", help="Only make and check the token")
    args = parser.parse_args()

    repo = args.repo
    if not repo and not args.no_save:
        repo = subprocess.run(["gh", "repo", "view", "--json", "nameWithOwner", "--jq", ".nameWithOwner"],
                              capture_output=True, text=True, check=True).stdout.strip()
    client_id = os.environ.get("CHROME_CLIENT_ID") or input("OAuth client ID: ").strip()
    client_secret = os.environ.get("CHROME_CLIENT_SECRET") or getpass.getpass("OAuth client secret (hidden): ").strip()
    extension_id = os.environ.get("CHROME_EXTENSION_ID") or DEFAULT_EXTENSION_ID

    verifier = secrets.token_urlsafe(64)
    challenge = base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest()).decode().rstrip("=")
    state = secrets.token_urlsafe(24)
    redirect = f"http://127.0.0.1:{args.port}"
    url = auth_url(client_id, redirect, state, challenge)
    print("Opening Google sign-in. If no browser opens, open this address:\n" + url, flush=True)
    webbrowser.open(url)
    code = wait_for_code(args.port, state)

    tokens = post(TOKEN_URL, {"client_id": client_id, "client_secret": client_secret, "code": code,
                              "code_verifier": verifier, "grant_type": "authorization_code", "redirect_uri": redirect})
    refresh_token = tokens.get("refresh_token")
    if not refresh_token:
        raise SystemExit("Google gave no refresh token. Remove the app's access at "
                         "https://myaccount.google.com/permissions and run this again.")
    state_now = can_read_item(client_id, client_secret, refresh_token, extension_id)
    print(f"New token works: item {extension_id} readable (upload state {state_now}).")
    if args.no_save:
        print("Not saved (--no-save).")
        return 0
    save_secret(repo, refresh_token)
    print(f"Saved as CHROME_REFRESH_TOKEN in {repo}.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
