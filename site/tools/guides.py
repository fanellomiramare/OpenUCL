"""Puts the two guides on the site, from the single-file web pages that Typst builds.

    python tools/guides.py user-guide.html technical-guide.html

Run it from site/ when a guide changes, after its PDF is in docs/. Each embedded picture becomes
a file of its own, loaded when it is reached, and data/guides.json gets the chapters and the size
of the PDF. Needs Pillow and pypdf.
"""
import base64, hashlib, html, io, json, re, shutil, sys, urllib.parse
from pathlib import Path

from PIL import Image
from pypdf import PdfReader

SITE = Path(__file__).resolve().parent.parent
BAR = ('<div style="background:#1b6e53;color:#fff;font:16px/1.4 system-ui,sans-serif;padding:10px 20px;display:flex;flex-wrap:wrap;gap:4px 24px">'
       '<a style="color:#fff;padding:6px 0" href="/documentation/">← OpenUCL documentation</a>'
       '<a style="color:#fff;padding:6px 0" href="/documentation/{name}.pdf">This guide as a PDF</a></div>')


def picture(uri, folder):
    """Writes the picture of a data: URI, returns its file name and its size."""
    kind, body = re.match(r"data:([\w/+-]+)(?:;charset=[\w-]+)?((?:;base64)?,.*)", uri, re.S).groups()
    data = base64.b64decode(body[8:]) if body.startswith(";base64,") else urllib.parse.unquote_to_bytes(body[1:])
    name = hashlib.sha256(data).hexdigest()[:12]
    if kind == "image/svg+xml":
        (folder / f"{name}.svg").write_bytes(data)
        return f"{name}.svg"
    image = Image.open(io.BytesIO(data))
    image.save(folder / f"{name}.webp", lossless=True, method=6)  # screenshots: sharp, and small
    return f"{name}.webp"


def publish(name, source):
    page = Path(source).read_text("utf8")
    folder = SITE / "static/documentation" / name
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    page = re.sub(r'(src|href)="(data:[^"]+)"', lambda m: f'{m[1]}="{picture(html.unescape(m[2]), folder)}"', page)
    assert "data:image" not in page, name
    page = page.replace('href="openucl.svg"', 'href="/openucl.svg"')
    page = re.sub(r"https://github.com/fanellomiramare/OpenUCL/blob/main/docs/([\w-]+)\.md", r"/documentation/\1/", page)
    page = page.replace("<img ", '<img loading="lazy" ')
    page = page.replace("<body>", "<body>" + BAR.format(name=name), 1)
    page = page.replace("</title>", f'</title><link rel="canonical" href="https://openucl.org/documentation/{name}/">'
                        '<style>@media(max-width:46rem){p,body>math{overflow:auto hidden}body>math{display:block math}}</style>', 1)  # long formulas on a phone
    (folder / "index.html").write_text(page, "utf8", newline="\n")

    contents = re.search(r"<nav.*?</nav>", page, re.S)[0]
    chapters = re.findall(r'<a [^>]*?href="#(chapter-\d+|ch\d+|app-\w)"><span class="[^"]+">(\w+)</span>\s*(.*?)</a>', contents, re.S)
    assert chapters, name
    pdf = SITE.parent / "docs" / f"{name}.pdf"
    version = re.search(r'^version = "(.+?)"', (SITE / "hugo.toml").read_text("utf8"), re.M)[1]
    assert version in page, f"{name} is not for {version}, the version in hugo.toml"
    return {"pages": len(PdfReader(pdf).pages), "mb": f"{pdf.stat().st_size / 1e6:.1f}",
            "chapters": [{"id": i, "number": n, "title": html.unescape(t)} for i, n, t in chapters]}


if __name__ == "__main__":
    guides = {"user": publish("user-guide", sys.argv[1]), "technical": publish("technical-guide", sys.argv[2])}
    (SITE / "data/guides.json").write_text(json.dumps(guides, indent=1, ensure_ascii=False) + "\n", "utf8", newline="\n")
    print({k: (g["pages"], len(g["chapters"])) for k, g in guides.items()})
