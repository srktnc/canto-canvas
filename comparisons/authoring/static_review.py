"""Static screening only. Model text is always data, never a command or program."""
import csv
import hashlib
import json
import re
import sys
from xml.etree import ElementTree

from trials import plan


def missing_checks(task, kit, text):
    blocks = re.findall(r"```[^\n]*\n(.*?)```", text, re.DOTALL)
    code = re.sub(r"(?m)^\s*//[^\n]*", "", "\n".join(blocks))
    checks = {
        "fence": bool(code.strip()),
        "balanced": all(code.count(a) == code.count(b) for a, b in ("{}", "()", "[]")),
    }
    required = {"mixer": ("gain", "reading", "mute", "status"),
                "settings": ("alerts", "sync", "info"), "queue": ()}[task]
    props = {"mixer": ("gain", "muted"), "settings": ("alerts", "sync"),
             "queue": ("files",)}[task]
    if kit == "Canto":
        root = None
        for block in blocks:
            if "<!DOCTYPE" in block.upper() or "<!ENTITY" in block.upper():
                continue
            try:
                root = ElementTree.fromstring(block.strip())
                break
            except ElementTree.ParseError:
                continue
        checks["component"] = root is not None and root.tag == "Component"
        checks["css"] = len(blocks) == 2 and bool(re.search(r"\{[^{}]*[a-z-]+\s*:\s*[^;{}]+[;}]", blocks[1])) and "const " not in blocks[1]
        checks["props"] = root is not None and all(
            re.search(rf"\b{name}\s*:", root.get("props", ""))
            or any(p.get("name") == name for p in root.findall("Prop")) for name in props)
        checks["events"] = all(v in code for v in {
            "queue": ("each=", "key=", 'on-click="Open"'),
            "mixer": ("bind-value=", "bind-checked=", "if="),
            "settings": ("bind-checked=", "if="),
        }[task])
    elif kit == "React":
        checks["component"] = "export default" in code
        checks["imports"] = not re.search(r"""from\s+['"]\.""", code)
        checks["props"] = all(re.search(rf"\b{name}\b", code) for name in props)
        checks["events"] = "onClick" in code and all(v in code for v in {
            "queue": (".map(", "open(", "key="),
            "mixer": ("onChange", "aria-checked", "Muted"),
            "settings": ("aria-checked",),
        }[task])
    else:
        checks["component"] = "import QtQuick" in code
        checks["props"] = all(re.search(rf"required\s+property\s+\w+\s+{name}\b", code)
                              for name in props)
        checks["events"] = "onClicked" in code and all(v in code for v in {
            "queue": ("signal opened(", "model:", "objectName:", "opened("),
            "mixer": ("onMoved", "visible:", "Muted"),
            "settings": ("checked:", "visible:"),
        }[task])
    attr = r"objectName\s*:" if kit == "Qt Quick" else r"\bid\s*="
    checks["ids"] = all(re.search(rf"""{attr}\s*['"]{name}['"]""", code) for name in required)
    if task == "settings":
        checks["breakpoint"] = bool(re.search(r"(?:max-width\s*:\s*480|width\s*<=?\s*(?:480|432))", code))
    return [key for key, passed in checks.items() if not passed]


def report(observations):
    trials = plan(216, 1)
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["trial", "input_tokens", "output_tokens", "elapsed_ms", "missing_markers", "response_sha256"])
    if len(observations) > len(trials):
        raise ValueError("unexpected observations")
    for i, trial in enumerate(trials):
        if i >= len(observations):
            writer.writerow([trial["id"], "", "", "", "not-measured", ""])
            continue
        row = observations[i]
        if row["id"] != trial["id"]:
            raise ValueError("trial order mismatch")
        missing = ["model-error"] if row.get("failure") else missing_checks(
            trial["task"], trial["toolkit"], row["text"])
        digest = hashlib.sha256(row["text"].encode()).hexdigest() if "text" in row else ""
        writer.writerow([row["id"], row.get("inputTokens"), row.get("outputTokens"),
                         row.get("elapsedMs"), " ".join(missing), digest])


if __name__ == "__main__":
    report([json.loads(line) for line in sys.stdin])
