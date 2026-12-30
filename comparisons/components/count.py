"""Run with uv run --no-project --with tiktoken==0.12.0 comparisons/components/count.py"""
from pathlib import Path
import tiktoken

encoding = tiktoken.get_encoding("o200k_base")
root = Path(__file__).resolve().parents[2]
print("fixture,expanded_tokens,compact_tokens")
for file, compact in [
    ("tests/keyed/list.ui", '<Component props="visible:bool,rows:strings,amount:f32">'),
    ("tools/canto-cli/src/templates/controls.ui", '<Component name="Controls" props="gain:f32,mute:bool">'),
]:
    original = (root / file).read_text()
    shorter = compact + original[original.rindex("/>", 0, original.index("<Style>")) + 2:]
    print(file, len(encoding.encode(original)), len(encoding.encode(shorter)), sep=",")
