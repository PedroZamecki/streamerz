#!/usr/bin/env python3
"""
Automated Extension Publisher for Chrome Web Store, Edge Add-ons, and Mozilla AMO.
Uses SHA-256 content caching to only upload/publish when extension files have actually changed.

--check only signs in to each store and reads the extension (nothing is packaged or uploaded), so
expired or refused credentials show up before a release needs them (the weekly scheduled run).
"""

import json
import os
import sys
from pathlib import Path

# Prevent dev/locale.py from shadowing the standard library locale module
if sys.path and sys.path[0] == str(Path(__file__).resolve().parent):
    sys.path.pop(0)

import argparse
import hashlib
import time
import urllib.error
import urllib.parse
import urllib.request

REPO_ROOT = Path(__file__).resolve().parent.parent
EXT_DIR = REPO_ROOT / "assets" / "tiktok-extension"
CACHE_FILE = REPO_ROOT / ".cache" / "tiktok-extension-cache.json"
DIST_DIR = REPO_ROOT / "dist"


def watch_files() -> list[str]:
    """Every bundled file of the extension, by path under assets/tiktok-extension."""
    return sorted(p.relative_to(EXT_DIR).as_posix() for p in EXT_DIR.rglob("*") if p.is_file())


# Every store call gives up after this long instead of hanging the job.
TIMEOUT = 60
# How long AMO may take to validate an upload before the run gives up (seconds).
AMO_VALIDATION_WAIT = 600
# Seconds to wait before trying again after a network error, a 429 or a 5xx (the stores have bad minutes).
RETRY_WAITS = (5, 20)
CHROME_TOKEN_HINT = ("Hint: CHROME_REFRESH_TOKEN is expired or revoked. Refresh it in repository secrets and publish "
                     "the Google OAuth app so tokens do not expire after 7 days.")
AMO_AGREEMENT_HINT = ("Hint: sign in to addons.mozilla.org with the account that owns the API key and accept the "
                      "Firefox Add-on Distribution Agreement at https://addons.mozilla.org/developers/addon/api/key/ "
                      "(AMO asks again whenever its terms change).")


def open_url(req, retry: bool = True):
    """urlopen with a timeout, tried again after a network error, a 429 or a 5xx when `retry` is on.

    Requests that create something once (a version, a submission) pass retry=False."""
    waits = RETRY_WAITS if retry else ()
    for wait in (*waits, None):
        try:
            return urllib.request.urlopen(req, timeout=TIMEOUT)
        except urllib.error.HTTPError as err:
            if wait is None or not (err.code == 429 or err.code >= 500):
                raise
            err.close()
            reason = f"HTTP {err.code}"
        except (urllib.error.URLError, TimeoutError, ConnectionError) as err:
            if wait is None:
                raise
            reason = str(err)
        print(f"      ({reason}; trying again in {wait}s)")
        time.sleep(wait)


def summary(*lines: str):
    """Lines for the run's summary page on GitHub (nothing outside Actions)."""
    path = os.environ.get("GITHUB_STEP_SUMMARY")
    if path:
        with open(path, "a", encoding="utf-8") as out:
            out.write("\n".join(lines) + "\n")


def compute_hash() -> tuple[str, dict[str, str]]:
    hasher = hashlib.sha256()
    file_hashes = {}
    for name in watch_files():
        p = EXT_DIR / name
        if p.exists():
            data = p.read_bytes()
            h = hashlib.sha256(data).hexdigest()
            file_hashes[name] = h
            hasher.update(name.encode("utf-8"))
            hasher.update(data)
    return hasher.hexdigest(), file_hashes


def load_cache() -> dict:
    if CACHE_FILE.exists():
        try:
            return json.loads(CACHE_FILE.read_text(encoding="utf-8"))
        except Exception:
            return {}
    return {}


def save_cache(cache_data: dict):
    CACHE_FILE.parent.mkdir(parents=True, exist_ok=True)
    CACHE_FILE.write_text(json.dumps(cache_data, indent=2), encoding="utf-8")


def format_http_error(step: str, err: urllib.error.HTTPError, secrets: tuple[str, ...] = ()) -> str:
    body = ""
    try:
        raw = err.read(400)
        if raw:
            body = " ".join(raw.decode("utf-8", errors="replace").split())
    except Exception:
        body = ""
    finally:
        try:
            err.close()
        except Exception:
            pass
    for secret in secrets:
        if secret:
            body = body.replace(secret, "***")
    if len(body) > 300:
        body = body[:300] + "..."
    detail = f" ({body})" if body else ""
    return f"{step}: HTTP {err.code} {err.reason}{detail}"


def publish_chrome(zip_path: Path):
    client_id = os.environ.get("CHROME_CLIENT_ID")
    client_secret = os.environ.get("CHROME_CLIENT_SECRET")
    refresh_token = os.environ.get("CHROME_REFRESH_TOKEN")
    ext_id = os.environ.get("CHROME_EXTENSION_ID")

    if not all([client_id, client_secret, refresh_token, ext_id]):
        print("  [-] Chrome Web Store: API credentials not set (CHROME_CLIENT_ID, etc.).")
        print("      Package ready for manual upload at:", zip_path)
        return False

    print("  [*] Uploading to Chrome Web Store...")
    step = "OAuth token refresh"
    token = ""
    try:
        # 1. Fetch OAuth access token
        token_url = "https://oauth2.googleapis.com/token"
        token_data = urllib.parse.urlencode({
            "client_id": client_id,
            "client_secret": client_secret,
            "refresh_token": refresh_token,
            "grant_type": "refresh_token",
        }).encode("utf-8")
        req = urllib.request.Request(token_url, data=token_data)
        with open_url(req) as resp:
            token = json.loads(resp.read())["access_token"]

        # 2. Upload zip
        step = "upload"
        upload_url = f"https://www.googleapis.com/upload/chromewebstore/v1.1/items/{ext_id}"
        req = urllib.request.Request(
            upload_url,
            data=zip_path.read_bytes(),
            headers={"Authorization": f"Bearer {token}", "x-goog-api-version": "2"},
            method="PUT",
        )
        with open_url(req) as resp:
            res = json.loads(resp.read())
            if res.get("uploadState") != "SUCCESS":
                errors = res.get("itemError", [])
                if any(e.get("error_code") == "PKG_INVALID_VERSION_NUMBER" for e in errors):
                    print("  [+] Chrome Web Store: Version already published/uploaded.")
                    return True
                print("      Chrome Web Store upload failed:", res)
                return False

        # 3. Publish as unlisted (publishTarget: default or trustedTesters)
        step = "publish"
        pub_url = f"https://www.googleapis.com/chromewebstore/v1.1/items/{ext_id}/publish"
        req = urllib.request.Request(
            pub_url,
            headers={"Authorization": f"Bearer {token}", "x-goog-api-version": "2"},
            method="POST",
        )
        with open_url(req, retry=False) as resp:
            print("  [+] Chrome Web Store: Successfully published item", ext_id)
            return True
    except urllib.error.HTTPError as err:
        msg = format_http_error(step, err, (client_secret, refresh_token, token))
        print(f"      Chrome Web Store API error ({msg})")
        if step == "OAuth token refresh" and "invalid_grant" in msg:
            print("      " + CHROME_TOKEN_HINT)
        return False
    except Exception as err:
        print(f"      Chrome Web Store API error ({step}): {err}")
        return False


def edge_headers(client_id: str, api_key: str, tenant_id: str | None) -> dict[str, str]:
    """The Partner Center API key, or an Azure AD token for it when a tenant is set and gives one."""
    headers = {"Authorization": f"ApiKey {api_key}", "X-ClientID": client_id}
    if tenant_id:
        try:
            token_url = f"https://login.microsoftonline.com/{tenant_id}/oauth2/v2.0/token"
            token_data = urllib.parse.urlencode({
                "client_id": client_id,
                "client_secret": api_key,
                "grant_type": "client_credentials",
                "scope": "https://api.addons.microsoftedge.microsoft.com/.default",
            }).encode("utf-8")
            req = urllib.request.Request(token_url, data=token_data)
            with open_url(req) as resp:
                token = json.loads(resp.read()).get("access_token")
                if token:
                    headers = {"Authorization": f"Bearer {token}"}
        except Exception:
            pass
    return headers


def publish_edge(zip_path: Path):
    client_id = os.environ.get("EDGE_CLIENT_ID")
    api_key = os.environ.get("EDGE_API_KEY")
    tenant_id = os.environ.get("EDGE_TENANT_ID")
    product_id = os.environ.get("EDGE_PRODUCT_ID", "98d0235c-b425-4d57-82f0-26c1f0b7dc71")

    if not all([client_id, api_key, product_id]):
        print("  [-] Microsoft Edge: API credentials not set (EDGE_CLIENT_ID, EDGE_API_KEY, etc.).")
        print("      Package ready for manual upload at:", zip_path)
        return False

    print("  [*] Uploading to Microsoft Edge Partner Center...")
    headers = edge_headers(client_id, api_key, tenant_id)

    step = "upload"
    try:
        # 2. Upload zip
        upload_url = f"https://api.addons.microsoftedge.microsoft.com/v1/products/{product_id}/submissions/draft/package"
        req = urllib.request.Request(
            upload_url,
            data=zip_path.read_bytes(),
            headers=dict(headers, **{"Content-Type": "application/zip"}),
            method="POST",
        )
        with open_url(req) as resp:
            print("  [+] Microsoft Edge: Successfully uploaded package for", product_id)

        # 3. Publish submission
        step = "submit"
        pub_url = f"https://api.addons.microsoftedge.microsoft.com/v1/products/{product_id}/submissions"
        req = urllib.request.Request(
            pub_url,
            headers=headers,
            method="POST",
        )
        with open_url(req, retry=False) as resp:
            print("  [+] Microsoft Edge: Successfully submitted for review!")
            return True
    except urllib.error.HTTPError as err:
        if err.code == 404:
            print("  ℹ Microsoft Edge returned 404 (Resource not found):")
            print("     NOTE: Microsoft Edge Add-ons API only supports UPDATES to already-submitted extensions.")
            print("     The initial draft must be manually published on Partner Center once.")
            err.close()
            return False
        print(f"      Microsoft Edge Add-ons API error ({format_http_error(step, err, (api_key,))})")
        return False
    except Exception as err:
        print(f"      Microsoft Edge Add-ons API error ({step}): {err}")
        return False


def amo_token(issuer: str, secret: str) -> str:
    """A short-lived JWT for the AMO API (HS256, as its docs describe)."""
    import base64
    import hmac
    import time

    def b64url(data: bytes) -> str:
        return base64.urlsafe_b64encode(data).decode("ascii").rstrip("=")

    now = int(time.time())
    payload = {"iss": issuer, "jti": hashlib.sha256(os.urandom(16)).hexdigest(), "iat": now, "exp": now + 60}
    segments = [
        b64url(json.dumps({"alg": "HS256", "typ": "JWT"}, separators=(",", ":")).encode()),
        b64url(json.dumps(payload, separators=(",", ":")).encode()),
    ]
    sig = hmac.new(secret.encode(), ".".join(segments).encode("ascii"), hashlib.sha256).digest()
    return f"{segments[0]}.{segments[1]}.{b64url(sig)}"


def firefox_version() -> tuple[str, str]:
    m = json.loads((EXT_DIR / "manifest.firefox.json").read_text(encoding="utf-8"))
    return m["browser_specific_settings"]["gecko"]["id"], m["version"]


# Firefox installs only signed add-ons, and AMO keeps an unlisted add-on's signed file private: each
# version is attached to a release of its own, where Streamerz downloads the one it was built for
# (src/tiktok_bridge.rs, firefox_xpi_url). A prerelease, so it never becomes the app's latest release.
def release_tag(version: str) -> str:
    return f"tiktok-extension-v{version}"


def xpi_name(version: str) -> str:
    return f"streamerz-tiktok-{version}.xpi"


def gh(*args: str, check: bool = True):
    import subprocess

    return subprocess.run(["gh", *args], capture_output=True, text=True, check=check)


def released(version: str) -> bool:
    found = gh("release", "view", release_tag(version), "--json", "assets", check=False)
    if found.returncode != 0:
        return False
    return any(a.get("name") == xpi_name(version) for a in json.loads(found.stdout).get("assets", []))


def signed_xpi_ok(data: bytes, addon_id: str, version: str) -> bool:
    """A signed add-on of this id and version (Firefox refuses anything else anyway)."""
    import io
    import zipfile

    try:
        with zipfile.ZipFile(io.BytesIO(data)) as z:
            names = set(z.namelist())
            m = json.loads(z.read("manifest.json"))
    except (zipfile.BadZipFile, KeyError, ValueError):
        return False
    signed = any(n.startswith("META-INF/") and n.endswith((".rsa", ".sig")) for n in names)
    gecko = m.get("browser_specific_settings", {}).get("gecko", {})
    return signed and gecko.get("id") == addon_id and m.get("version") == version


def signed_xpi(issuer: str, secret: str, addon_id: str, version: str, wait: int = 900) -> bytes:
    """Waits for AMO to sign the version, then downloads its file."""
    base = f"https://addons.mozilla.org/api/v5/addons/addon/{urllib.parse.quote(addon_id)}/versions/"
    deadline = time.monotonic() + wait
    while True:
        info = None
        for number in (f"v{version}", version):
            req = urllib.request.Request(base + urllib.parse.quote(number) + "/", headers={"Authorization": f"JWT {amo_token(issuer, secret)}"})
            try:
                with open_url(req) as resp:
                    info = json.loads(resp.read())
                    break
            except urllib.error.HTTPError as err:
                if err.code != 404:
                    raise
        file = (info or {}).get("file") or {}
        if file.get("status") == "public" and file.get("url"):
            req = urllib.request.Request(file["url"], headers={"Authorization": f"JWT {amo_token(issuer, secret)}"})
            with open_url(req) as resp:
                return resp.read()
        if time.monotonic() > deadline:
            raise RuntimeError(f"AMO has not signed {version} yet (file status {file.get('status')!r})")
        time.sleep(20)


def release_firefox() -> bool:
    """Attaches the signed Firefox add-on to its release, once."""
    issuer = os.environ.get("AMO_JWT_ISSUER")
    secret = os.environ.get("AMO_JWT_SECRET")
    if not all([issuer, secret, os.environ.get("GH_TOKEN")]):
        print("  [-] Firefox release: AMO or GitHub credentials not set.")
        return False
    addon_id, version = firefox_version()
    if released(version):
        print(f"  [+] Firefox release: {release_tag(version)} already has {xpi_name(version)}")
        return True
    try:
        data = signed_xpi(issuer, secret, addon_id, version)
    except Exception as err:
        print(f"      Firefox release: {err}")
        return False
    if not signed_xpi_ok(data, addon_id, version):
        print("      Firefox release: AMO's file is not the signed add-on it should be")
        return False
    path = DIST_DIR / xpi_name(version)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    tag = release_tag(version)
    if gh("release", "view", tag, check=False).returncode == 0:
        gh("release", "upload", tag, str(path), "--clobber")
    else:
        target = os.environ.get("GITHUB_SHA")
        gh("release", "create", tag, str(path), "--prerelease", "--latest=false",
           "--title", f"TikTok extension {version}",
           "--notes", f"The signed Firefox add-on of the Streamerz TikTok extension {version}. Streamerz installs it itself from Accounts > TikTok.",
           *(["--target", target] if target else []))
    print(f"  [+] Firefox release: {xpi_name(version)} attached to {tag}")
    return True


def publish_firefox(zip_path: Path):
    issuer = os.environ.get("AMO_JWT_ISSUER")
    secret = os.environ.get("AMO_JWT_SECRET")

    if not all([issuer, secret]):
        print("  [-] Mozilla AMO: API credentials not set (AMO_JWT_ISSUER, AMO_JWT_SECRET).")
        print("      Package ready for manual upload at:", zip_path)
        return False

    print("  [*] Uploading to Mozilla AMO Add-on Signing API...")
    step = "upload"
    try:
        addon_id, version = firefox_version()

        def make_token():
            return amo_token(issuer, secret)

        # 1. Check if version already published
        try:
            chk_req = urllib.request.Request(
                f"https://addons.mozilla.org/api/v5/addons/addon/{urllib.parse.quote(addon_id)}/",
                headers={"Authorization": f"JWT {make_token()}"},
            )
            with open_url(chk_req) as resp:
                info = json.loads(resp.read())
                latest = (info.get("latest_unlisted_version") or {}).get("version")
                if latest == version:
                    print(f"  [+] Mozilla AMO: Version {version} is already published and signed!")
                    return True
        except Exception:
            pass

        # 2. Upload to validation pipeline
        boundary = "----FormBoundary" + hashlib.md5(str(time.time()).encode()).hexdigest()
        body = (
            f"--{boundary}\r\n"
            f'Content-Disposition: form-data; name="channel"\r\n\r\n'
            f"unlisted\r\n"
            f"--{boundary}\r\n"
            f'Content-Disposition: form-data; name="upload"; filename="streamerz-tiktok-firefox.zip"\r\n'
            f"Content-Type: application/zip\r\n\r\n"
        ).encode("utf-8") + zip_path.read_bytes() + f"\r\n--{boundary}--\r\n".encode("utf-8")

        req = urllib.request.Request(
            "https://addons.mozilla.org/api/v5/addons/upload/",
            data=body,
            headers={
                "Authorization": f"JWT {make_token()}",
                "Content-Type": f"multipart/form-data; boundary={boundary}",
            },
            method="POST",
        )
        with open_url(req) as resp:
            upload_uuid = json.loads(resp.read())["uuid"]

        # 3. Wait for validation (it can take minutes when AMO is busy; submitting earlier fails).
        step = "validation poll"
        deadline = time.monotonic() + AMO_VALIDATION_WAIT
        while True:
            time.sleep(5)
            poll_req = urllib.request.Request(
                f"https://addons.mozilla.org/api/v5/addons/upload/{upload_uuid}/",
                headers={"Authorization": f"JWT {make_token()}"},
            )
            with open_url(poll_req) as resp:
                poll_res = json.loads(resp.read())
            if poll_res.get("processed"):
                if not poll_res.get("valid"):
                    print(f"      Mozilla AMO validation failed: {poll_res.get('validation')}")
                    return False
                break
            if time.monotonic() > deadline:
                print(f"      Mozilla AMO: validation did not finish in {AMO_VALIDATION_WAIT // 60} minutes; run the workflow again later.")
                return False

        # 4. Create version
        step = "version submit"
        ver_url = f"https://addons.mozilla.org/api/v5/addons/addon/{urllib.parse.quote(addon_id)}/versions/"
        req = urllib.request.Request(
            ver_url,
            data=json.dumps({"upload": upload_uuid}).encode("utf-8"),
            headers={"Authorization": f"JWT {make_token()}", "Content-Type": "application/json"},
            method="POST",
        )
        with open_url(req, retry=False) as resp:
            print("  [+] Mozilla AMO: Uploaded and submitted version", version)
            return True
    except urllib.error.HTTPError as err:
        msg = format_http_error(step, err, (secret,))
        print(f"      Mozilla AMO error ({msg})")
        if err.code == 403 and "Agreement" in msg:
            print("      " + AMO_AGREEMENT_HINT)
        return False
    except Exception as err:
        print(f"      Mozilla AMO error ({step}): {err}")
        return False


def http_problem(step: str, err: urllib.error.HTTPError, secrets: tuple[str, ...]) -> str:
    msg = format_http_error(step, err, secrets)
    if "invalid_grant" in msg:
        msg += ". " + CHROME_TOKEN_HINT
    if err.code == 403 and "Agreement" in msg:
        msg += ". " + AMO_AGREEMENT_HINT
    return msg


def check_chrome() -> tuple[bool, str]:
    client_id, client_secret = os.environ.get("CHROME_CLIENT_ID"), os.environ.get("CHROME_CLIENT_SECRET")
    refresh_token, ext_id = os.environ.get("CHROME_REFRESH_TOKEN"), os.environ.get("CHROME_EXTENSION_ID")
    if not all([client_id, client_secret, refresh_token, ext_id]):
        return False, "credentials not set (CHROME_CLIENT_ID, CHROME_CLIENT_SECRET, CHROME_REFRESH_TOKEN, CHROME_EXTENSION_ID)"
    step, token = "OAuth token refresh", ""
    try:
        data = urllib.parse.urlencode({"client_id": client_id, "client_secret": client_secret,
                                       "refresh_token": refresh_token, "grant_type": "refresh_token"}).encode()
        with open_url(urllib.request.Request("https://oauth2.googleapis.com/token", data=data)) as resp:
            token = json.loads(resp.read())["access_token"]
        step = "item read"
        req = urllib.request.Request(
            f"https://www.googleapis.com/chromewebstore/v1.1/items/{ext_id}?projection=DRAFT",
            headers={"Authorization": f"Bearer {token}", "x-goog-api-version": "2"})
        with open_url(req) as resp:
            item = json.loads(resp.read())
        return True, f"signed in; item {item.get('id', ext_id)} reachable (upload state {item.get('uploadState', 'unknown')})"
    except urllib.error.HTTPError as err:
        return False, http_problem(step, err, (client_secret, refresh_token, token))
    except Exception as err:
        return False, f"{step}: {err}"


def check_edge() -> tuple[bool, str]:
    client_id, api_key = os.environ.get("EDGE_CLIENT_ID"), os.environ.get("EDGE_API_KEY")
    product_id = os.environ.get("EDGE_PRODUCT_ID", "98d0235c-b425-4d57-82f0-26c1f0b7dc71")
    if not all([client_id, api_key, product_id]):
        return False, "credentials not set (EDGE_CLIENT_ID, EDGE_API_KEY)"
    headers = edge_headers(client_id, api_key, os.environ.get("EDGE_TENANT_ID"))
    req = urllib.request.Request(
        f"https://api.addons.microsoftedge.microsoft.com/v1/products/{product_id}/submissions/draft", headers=headers)
    try:
        with open_url(req):
            return True, f"signed in; product {product_id} reachable"
    except urllib.error.HTTPError as err:
        if err.code == 404:
            # Accepted, with no draft open right now (the API answers 401 or 403 to refused credentials).
            err.close()
            return True, f"signed in; product {product_id} has no open draft"
        return False, http_problem("draft read", err, (api_key,))
    except Exception as err:
        return False, f"draft read: {err}"


def check_firefox() -> tuple[bool, str]:
    issuer, secret = os.environ.get("AMO_JWT_ISSUER"), os.environ.get("AMO_JWT_SECRET")
    if not all([issuer, secret]):
        return False, "credentials not set (AMO_JWT_ISSUER, AMO_JWT_SECRET)"
    addon_id, _ = firefox_version()
    req = urllib.request.Request(
        f"https://addons.mozilla.org/api/v5/addons/addon/{urllib.parse.quote(addon_id)}/",
        headers={"Authorization": f"JWT {amo_token(issuer, secret)}"})
    step = "add-on read"
    try:
        with open_url(req) as resp:
            info = json.loads(resp.read())
        latest = (info.get("latest_unlisted_version") or {}).get("version", "none")
        # Reading works before AMO's agreement is accepted; uploading doesn't. An empty upload creates
        # nothing: AMO answers 400 (no file) when uploads are allowed and 403 when they aren't.
        step = "upload permission"
        probe = urllib.request.Request(
            "https://addons.mozilla.org/api/v5/addons/upload/", data=b"{}", method="POST",
            headers={"Authorization": f"JWT {amo_token(issuer, secret)}", "Content-Type": "application/json"})
        try:
            with open_url(probe, retry=False):
                pass
        except urllib.error.HTTPError as err:
            if err.code in (401, 403):
                raise
            err.close()
        return True, f"signed in, uploads allowed; {addon_id} reachable (latest unlisted version {latest})"
    except urllib.error.HTTPError as err:
        return False, http_problem(step, err, (secret,))
    except Exception as err:
        return False, f"{step}: {err}"


CHECKS = {"chrome": check_chrome, "edge": check_edge, "firefox": check_firefox}
STORE_NAMES = {"chrome": "Chrome Web Store", "edge": "Microsoft Edge Add-ons", "firefox": "Mozilla AMO"}


def check_stores(selected: list[str]) -> int:
    """Signs in to each selected store and reads the extension; uploads nothing."""
    print("[CREDENTIALS CHECK]")
    rows = ["### Extension store credentials", "", "| Store | Result |", "| --- | --- |"]
    failed = []
    for store in selected:
        ok, detail = CHECKS[store]()
        print(f"  [{'+' if ok else '-'}] {STORE_NAMES[store]}: {detail}")
        rows.append(f"| {STORE_NAMES[store]} | {'ok' if ok else 'FAILED'}: {detail.replace('|', '/')} |")
        if not ok:
            failed.append(store)
    summary(*rows)
    if failed:
        print(f"Credentials check failed for {', '.join(failed)}: fix them before the next publish.")
        return 1
    return 0


ALL_STORES = ("chrome", "edge", "firefox")


def parse_stores(raw: str) -> list[str]:
    text = (raw or "all").strip().lower()
    if not text or text == "all":
        return list(ALL_STORES)
    selected = []
    for part in text.split(","):
        name = part.strip()
        if not name:
            continue
        if name == "all":
            return list(ALL_STORES)
        if name not in ALL_STORES:
            raise ValueError(f"Unknown store {name!r}; expected one of: all, {', '.join(ALL_STORES)}")
        if name not in selected:
            selected.append(name)
    if not selected:
        return list(ALL_STORES)
    return selected


def load_store_state(cache: dict) -> dict[str, dict]:
    raw_stores = cache.get("stores")
    if isinstance(raw_stores, dict):
        return {
            store: dict(entry)
            for store, entry in raw_stores.items()
            if store in ALL_STORES and isinstance(entry, dict)
        }
    combined = cache.get("combined_hash")
    if combined:
        version = cache.get("version")
        return {
            store: {"hash": combined, "version": version}
            for store in ALL_STORES
        }
    return {}


def main():
    parser = argparse.ArgumentParser(description="Check for extension changes and publish updates.")
    parser.add_argument("--force", action="store_true", help="Force rebuild and publish selected stores ignoring cache")
    parser.add_argument(
        "--stores",
        default="all",
        help="Stores to publish: all, or comma-separated subset of chrome,edge,firefox",
    )
    parser.add_argument("--check", action="store_true",
                        help="Only sign in to the selected stores and read the extension; upload nothing")
    args = parser.parse_args()

    try:
        selected = parse_stores(args.stores)
    except ValueError as err:
        print(f"Invalid --stores value: {err}")
        return 1
    if args.check:
        return check_stores(selected)

    current_hash, file_hashes = compute_hash()
    cache = load_cache()
    stores = load_store_state(cache)
    _, version = firefox_version()

    # Reject changed extension files when the manifest version was not bumped.
    checks = [("cache", cache.get("combined_hash"), cache.get("version"))]
    checks.extend((store, entry.get("hash"), entry.get("version")) for store, entry in stores.items())
    for label, prev_hash, prev_version in checks:
        if prev_hash and prev_hash != current_hash and prev_version == version:
            print(f"Extension files changed without a version bump (still {version}; {label} already published).")
            return 1

    needs_upload = {
        store: args.force or stores.get(store, {}).get("hash") != current_hash
        for store in selected
    }
    any_upload = any(needs_upload.values())

    if any_upload:
        print("[CHANGES DETECTED] Publishing TikTok extension", version)
        print(f"  Selected stores: {', '.join(selected)}")
        print(f"  New SHA-256: {current_hash[:16]}...")
        import subprocess
        subprocess.run([sys.executable, str(REPO_ROOT / "dev" / "package-extensions.py")], check=True)
    else:
        print("[CACHE HIT] Selected stores are already published for this content.")
        print(f"  Selected stores: {', '.join(selected)}")
        print(f"  Current SHA-256: {current_hash[:16]}...")

    chrome_zip = DIST_DIR / "streamerz-tiktok-chrome.zip"
    edge_zip = DIST_DIR / "streamerz-tiktok-edge.zip"
    firefox_zip = DIST_DIR / "streamerz-tiktok-firefox.zip"

    print("\n[PUBLISHING STATUS]")
    dirty = False
    store_ok = {}

    for store in selected:
        entry = dict(stores.get(store) or {})
        if store == "chrome":
            if not needs_upload["chrome"]:
                print(f"  [=] Chrome Web Store: already published for {version}, skipping.")
                ok = True
                if entry.get("version") is None:
                    entry["version"] = version
                    stores["chrome"] = entry
                    dirty = True
            else:
                ok = publish_chrome(chrome_zip)
                if ok:
                    stores["chrome"] = {"hash": current_hash, "version": version}
                    dirty = True
        elif store == "edge":
            if not needs_upload["edge"]:
                print(f"  [=] Microsoft Edge: already published for {version}, skipping.")
                ok = True
                if entry.get("version") is None:
                    entry["version"] = version
                    stores["edge"] = entry
                    dirty = True
            else:
                ok = publish_edge(edge_zip)
                if ok:
                    stores["edge"] = {"hash": current_hash, "version": version}
                    dirty = True
        elif store == "firefox":
            if not needs_upload["firefox"]:
                print(f"  [=] Mozilla AMO: already submitted for {version}, skipping upload.")
                submitted = True
                if entry.get("version") is None:
                    entry["version"] = version
                    dirty = True
            else:
                submitted = publish_firefox(firefox_zip)
                if submitted:
                    entry = {"hash": current_hash, "version": version, "released": False}
                    dirty = True
            if submitted:
                # A signed Firefox file that never made it to its release (AMO was slow) is attached now.
                if release_firefox():
                    if not entry.get("released"):
                        entry["released"] = True
                        dirty = True
                    ok = True
                else:
                    ok = False
                stores["firefox"] = entry
            else:
                ok = False
        store_ok[store] = ok

    all_published = (
        all(stores.get(s, {}).get("hash") == current_hash for s in ALL_STORES)
        and bool(stores.get("firefox", {}).get("released"))
    )
    if dirty or (all_published and (cache.get("combined_hash") != current_hash or cache.get("version") != version)):
        cache["stores"] = stores
        if any_upload or "file_hashes" not in cache:
            cache["file_hashes"] = file_hashes
        if all_published:
            cache["combined_hash"] = current_hash
            cache["version"] = version
        save_cache(cache)
        print("\n[+] Cache updated at .cache/tiktok-extension-cache.json")

    rows = [f"### TikTok extension {version}", "", "| Store | Result |", "| --- | --- |"]
    for store, ok in store_ok.items():
        result = "failed (see the log)" if not ok else ("published" if needs_upload[store] else "already published")
        rows.append(f"| {STORE_NAMES[store]} | {result} |")
    summary(*rows)

    failed = [s for s, ok in store_ok.items() if not ok]
    if failed:
        print(f"Publishing incomplete ({', '.join(failed)} failed). Successful stores were recorded so the next run skips them.")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
