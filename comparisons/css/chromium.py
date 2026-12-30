"""Regenerate browser geometry with a temporary profile and no remote assets."""
import html
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

cases = [
    "Root{flex-direction:row;gap:4px}A{width:30px}B{flex:1}",
    "Root{display:grid;grid-template-columns:2fr 3fr;column-gap:10px}",
    "Root{display:grid;grid-template-columns:repeat(3,1fr)}B{grid-column:span 2}",
    "Root{position:relative}B{position:absolute;inset:10px 20px 30px 40px}",
    "Root{direction:rtl}B{width:40px;margin-inline-start:18px}",
    "Root{--pad:10px;padding:var(--pad)}B{width:calc(100% - 2px);height:25%}",
    "Root:has(> A + B){padding:4px}B{height:16px}",
    "Root{align-items:center}B{width:clamp(30px,50%,130px);height:18px}",
    "Root{flex-direction:row-reverse}A{width:64px}B{width:16px}",
    "@layer a,b;@layer a{B{width:60px}}@layer b{B{width:12px;width:revert-layer}}",
]
with tempfile.TemporaryDirectory() as d:
    page = Path(d) / "measure.html"
    page.write_text("""<!doctype html><style>
    body{margin:0} *{box-sizing:border-box}
    :where(root,a,b){display:flex;flex-direction:column;flex-shrink:0}
    :where(root){width:240px;height:120px}
    </style><style id="fixture"></style><root><a></a><b></b></root>
    <script>const result = """ + json.dumps(cases) + """.map(css => {
      document.querySelector('#fixture').textContent = css;
      const {x,y,width,height}=document.querySelector('b').getBoundingClientRect();
      return [css,[x,y,width,height]];
    });
    document.body.innerHTML='<pre></pre>';
    document.querySelector('pre').textContent=JSON.stringify(result);
    </script>""")
    browser = sys.argv[1]
    out = subprocess.check_output([browser, "--headless", "--disable-background-networking",
        "--disable-extensions", "--user-data-dir="+d+"/profile", "--dump-dom", page.as_uri()],
        text=True, timeout=30)
    rows = json.loads(html.unescape(re.search(r"<pre>(.*?)</pre>", out)[1]))
    assert [row[0] for row in rows] == cases
    (Path(__file__).resolve().parents[2] / "tests/chromium_geometry.json").write_text(
        "[\n  " + ",\n  ".join(map(json.dumps,rows)) + "\n]\n")
    print(subprocess.check_output([browser, "--version"], text=True))
