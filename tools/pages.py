"""Stage the public GitHub Pages guide from an allowlist of local assets."""
from pathlib import Path
import re
import shutil

root = Path(__file__).resolve().parents[1]
stage = root / "target/public/pages"
stage.mkdir(exist_ok=True, parents=True)
docs = root / "docs"
base = "https://github.com/srktnc/canto-canvas/blob/main/"
def link(match):
    path = (docs / match[1]).resolve()
    if not path.is_file():
        raise ValueError(path)
    return 'href="' + base + path.relative_to(root).as_posix() + '"'

html = (docs / "index.html").read_text()
html = re.sub(r'href="((?:\.\./[^"]+|[^"]+\.md))"', link, html)
(stage / "index.html").write_text(html)
(stage / "site.css").write_text((docs / "site.css").read_text().replace("../crates/graphics/canto-paint/fonts/", "fonts/"))
shutil.copy2(docs / "site.js", stage)
for image in re.findall(r'(?:src|data-image)="([\w-]+\.png)"', html):
    shutil.copy2(docs / image, stage)
(stage / "fonts").mkdir(exist_ok=True)
for font in ["inter", "dmserifdisplay"]:
    for ext in [".ttf", ".txt"]:
        shutil.copy2(root / "crates/graphics/canto-paint/fonts" / (font + ext), stage / "fonts")
(stage / ".nojekyll").touch()

for url in re.findall(r"url\(([^)]+)\)", (stage / "site.css").read_text()):
    asset = (stage / url.strip("\"'")).resolve()
    if not asset.is_relative_to(stage) or not asset.is_file():
        raise ValueError(f"missing staged asset {url}")
