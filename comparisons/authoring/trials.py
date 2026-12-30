"""Prepare isolated model trials and aggregate reviewed attempt records offline."""
import argparse
import json
import random
from pathlib import Path
from statistics import median

ROOT = Path(__file__).resolve().parents[2]
TOOLKITS = {
    "Canto": "Return view.ui and view.css. Declare typed props. Use IDs, bind-* and if. For queue use a keyed open button dispatching Open.",
    "React": "Return a JSX default export function receiving props. Use element IDs, aria-checked and the open(filename) callback for queue.",
    "Qt Quick": "Return one Qt Quick Controls QML component with required root properties. Use objectName for IDs and the opened(string name) signal for queue.",
}
TASKS = {
    "mixer": "Build a monitor mixer. Slider gain controls a number from 0 to 1. Label reading shows Gain 0.75 at 0.75. Button mute toggles muted. Show status Muted only while muted.",
    "queue": "Build an export queue with one focusable button per file in order. Use each filename as label and as Qt objectName. Activate the chosen filename by keyboard or click.",
    "settings": "Build Preferences. Checkbox buttons alerts and sync toggle their respective booleans. Show info only while sync is on. Stack controls below 480px.",
}


def plan(seed, rounds):
    if type(rounds) is not int or not 1 <= rounds <= 1000:
        raise ValueError("expected 1 to 1000 rounds")
    rng = random.Random(seed)
    trials = []
    for i in range(rounds):
        block = []
        for task, brief in TASKS.items():
            props = json.loads((ROOT / "recipes" / task / "view.props.json").read_text())
            for toolkit, contract in TOOLKITS.items():
                block.append({"id": f"{i+1}/{task}/{toolkit}", "task": task, "toolkit": toolkit,
                              "prompt": f"{brief} {contract} Initial props: {json.dumps(props)}"})
        rng.shuffle(block)
        trials.extend(block)
    return trials


def score(trials, records):
    by_id = {}
    sessions = set()
    models = set()
    for record in records:
        key = record["id"]
        if key in by_id or not record["session"] or record["session"] in sessions:
            raise ValueError(f"{key}: duplicate trial or reused session")
        sessions.add(record["session"])
        if not record["model"] or not record["environment"]:
            raise ValueError(f"{key}: record model revision and environment")
        models.add((record["model"], record["environment"]))
        attempts = record["attempts"]
        if not 1 <= len(attempts) <= 3:
            raise ValueError(f"{key}: expected one initial attempt and up to two repairs")
        for index, step in enumerate(attempts):
            if type(step["passed"]) is not bool or (step["passed"] and index != len(attempts)-1):
                raise ValueError(f"{key}: stop after the first success")
            if not step["evidence"]:
                raise ValueError(f"{key}: retain harness output, including failures")
            for field in ("input_tokens", "output_tokens", "elapsed_ms", "cost_microusd"):
                if type(step[field]) is not int or step[field] < 0:
                    raise ValueError(f"{key}: invalid provider measurement {field}")
        by_id[key] = attempts
    if len(models) != 1 or set(by_id) != {t["id"] for t in trials}:
        raise ValueError("expected one model/environment and every planned run, including failures")
    model, environment = models.pop()
    results = {}
    for toolkit in TOOLKITS:
        runs = [by_id[t["id"]] for t in trials if t["toolkit"] == toolkit]
        first = sum(r[0]["passed"] for r in runs)
        final = sum(r[-1]["passed"] for r in runs)
        results[toolkit] = {
            "runs": len(runs), "first_pass_rate": first / len(runs),
            "repaired": final-first, "final_pass_rate": final / len(runs),
            "repairs": sum(len(r)-1 for r in runs),
            "median_elapsed_ms": median(sum(a["elapsed_ms"] for a in r) for r in runs),
            **{field: sum(a[field] for r in runs for a in r)
               for field in ("input_tokens", "output_tokens", "cost_microusd")},
        }
    return {"model": model, "environment": environment, "results": results}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rounds", type=int, default=1)
    parser.add_argument("--seed", type=int, default=216)
    parser.add_argument("--records", type=Path, help="Score reviewed JSON lines in place of planning")
    args = parser.parse_args()
    trials = plan(args.seed, args.rounds)
    if args.records:
        with args.records.open() as stream:
            print(json.dumps(score(trials, map(json.loads, stream)), indent=2))
    else:
        for trial in trials:
            print(json.dumps(trial))
