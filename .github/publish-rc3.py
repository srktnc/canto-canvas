"""One-time bootstrap of the 55 crates required by canto-canvas RC3."""
import datetime
import json
import os
import subprocess
import sys
import time
import urllib.error
import urllib.request

VERSION = "1.0.0-rc.3"
REVISION = "52c4731f7a7947188f66560dd7edefa6fb0cd03c"
AGENT = "Canto release (https://github.com/srktnc/canto-canvas)"
token = os.environ.pop("CARGO_REGISTRY_TOKEN", "")


def plan():
    if subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip() != REVISION:
        sys.exit("Unexpected source revision")
    data = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version=1"]
    ))
    packages = {p["name"]: p for p in data["packages"] if p["publish"] != []}
    order = []

    def visit(name):
        if name in order:
            return
        package = packages[name]
        if package["version"] != VERSION or not name.startswith("canto-"):
            sys.exit("Unexpected package")
        for dep in sorted(d["name"] for d in package["dependencies"] if "path" in d):
            visit(dep)
        order.append(name)

    visit("canto-canvas")
    if len(order) != 55 or set(packages) - set(order) != {"canto-lsp"}:
        sys.exit("Unexpected release graph")
    return order


def published(name):
    url = f"https://crates.io/api/v1/crates/{name}/{VERSION}"
    request = urllib.request.Request(url, headers={"User-Agent": AGENT})
    for attempt in range(5):
        time.sleep(1.1)
        try:
            with urllib.request.urlopen(request, timeout=25) as response:
                row = json.load(response)["version"]
        except urllib.error.HTTPError as exc:
            if exc.code == 404:
                return None
            if exc.code != 429 and exc.code < 500:
                raise
        except (urllib.error.URLError, TimeoutError):
            pass
        else:
            if row["yanked"] or (row["published_by"] or {}).get("login") != "srktnc":
                sys.exit(f"Unexpected publisher or yanked release for {name}")
            return datetime.datetime.fromisoformat(row["created_at"]).timestamp()
        time.sleep(5 * (attempt + 1))
    sys.exit(f"Cannot verify {name}")


def upload(name):
    # This exact source passed tools/verify-packages.sh locally. Never run builds with the token.
    for attempt in range(3):
        result = subprocess.run(
            ["cargo", "publish", "--locked", "--no-verify", "--registry", "crates-io", "-p", name],
            env={**os.environ, "CARGO_REGISTRY_TOKEN": token},
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=300,
        )
        print(result.stdout.replace(token, "***"), flush=True)
        if result.returncode == 0:
            break
        if "429" not in result.stdout and "rate limit" not in result.stdout.lower():
            sys.exit(f"Publish failed for {name}")
        time.sleep(610)
    for _ in range(12):
        created = published(name)
        if created:
            return created
        time.sleep(10)
    sys.exit(f"Cannot confirm publication of {name}")


def main():
    names = plan()
    if sys.argv[1:] == ["--plan"]:
        print(*names)
        return
    if not token or os.environ.get("GITHUB_REF") != "refs/heads/release/crates-rc3":
        sys.exit("Missing release credential or wrong branch")
    second = os.environ["BATCH"] == "2"
    last = 0
    for i, name in enumerate(names if second else names[:30], 1):
        created = published(name)
        if not created:
            if second and i <= 30:
                sys.exit(f"Missing first batch dependency {name}")
            # Five new names initially, then one every ten minutes, including across jobs.
            delay = max(0, last + 605 - time.time()) if i > 5 else 0
            print(f"{i}/55 {name} in {delay:.0f}s", flush=True)
            time.sleep(delay)
            created = upload(name)
        last = max(last, created)
        print(f"Verified {i}/55 {name} {VERSION}", flush=True)
    if second:
        request = urllib.request.Request(
            "https://crates.io/api/v1/tokens/current", method="DELETE",
            headers={"User-Agent": AGENT, "Authorization": token},
        )
        with urllib.request.urlopen(request, timeout=30) as response:
            if response.status != 204:
                sys.exit("Check token revocation")
        print("All 55 packages verified. Temporary token revoked.")


if __name__ == "__main__":
    main()
