"""Measure checked-in inputs only. No model or generation service is called."""
import csv
from pathlib import Path
import tiktoken

root = Path(__file__).resolve().parents[2]
enc = tiktoken.get_encoding("o200k_base")
with Path(__file__).with_name("tokens.csv").open("w") as out:
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(["case", "rjx_bytes", "rjx_tokens", "rust_bytes", "rust_tokens"])
    for name in ["Counter", "Inbox"]:
        source = (root / f"crates/language/canto-rjx/{name}.rjx").read_text()
        generated = (root / f"tools/canto-cli/tests/fixtures/{name.lower()}.rs.in").read_text()
        writer.writerow([name, len(source.encode()), len(enc.encode(source)),
                         len(generated.encode()), len(enc.encode(generated))])
