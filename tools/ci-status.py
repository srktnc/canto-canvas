"""Check qualification for the exact revision. Queued jobs are never a pass."""
import json
import subprocess
import sys

def gh(path):
    return json.loads(subprocess.check_output(["gh", "api", "repos/{owner}/{repo}/"+path]))

sha = subprocess.check_output(["git","rev-parse","--verify",sys.argv[1] if len(sys.argv)>1 else "HEAD"],text=True).strip()
runs = gh(f"actions/workflows/verify.yml/runs?head_sha={sha}&per_page=1")["workflow_runs"]
if not runs:
    raise SystemExit("No verification run for "+sha)
run = runs[0]
jobs = gh(f"actions/runs/{run['id']}/jobs")["jobs"]
print(run["html_url"], sha)
for job in jobs:
    print(job["name"], job["conclusion"] or job["status"], job["runner_name"] or "unassigned")
expected = {"desktop (ubuntu-latest)", "desktop (windows-latest)", "desktop (macos-latest)", "portable", "android-apk"}
if run["conclusion"] != "success" or not expected.issubset({j["name"] for j in jobs if j["conclusion"]=="success"}):
    raise SystemExit("Qualification pending or failed")
