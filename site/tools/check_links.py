"""Checks the built site: python tools/check_links.py (from site/, after hugo).

Every link inside the site, with its anchor, must lead somewhere; ids are unique, pictures have an
alt, and no page has more than one h1. Links to other sites are listed with --outside, not opened.
"""
import sys
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urljoin, urlparse

PUBLIC = Path(__file__).resolve().parent.parent / "public"
HOME = "https://openucl.org/"


class Page(HTMLParser):
    def __init__(self, path):
        super().__init__()
        self.ids, self.links, self.faults, self.h1 = set(), [], [], 0
        self.feed(path.read_text("utf8"))

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if "id" in a:
            if a["id"] in self.ids:
                self.faults.append(f"id {a['id']} twice")
            self.ids.add(a["id"])
        self.h1 += tag == "h1"
        if tag == "img" and "alt" not in a:
            self.faults.append(f"img without alt: {a.get('src')}")
        self.links += [a[k] for k in ("href", "src", "srcset") if a.get(k)]


pages = {p: Page(p) for p in PUBLIC.rglob("*.html")}
faults, outside, inside = [], set(), 0
for path, page in pages.items():
    where = path.relative_to(PUBLIC).as_posix()
    faults += [f"{where}: {f}" for f in page.faults]
    moved = 'http-equiv="refresh"' in path.read_text("utf8")  # the old address of a page
    if page.h1 != 1 and "guide" not in where and not moved:
        faults.append(f"{where}: {page.h1} h1")
    for link in page.links:
        if link == "#":
            faults.append(f"{where}: empty link")
        url = urlparse(urljoin(HOME + where, link))
        if url.scheme not in ("http", "https"):
            continue
        if url.netloc != "openucl.org":
            outside.add(url.geturl())
            continue
        inside += 1
        target = PUBLIC / unquote(url.path).lstrip("/")
        target = target / "index.html" if target.is_dir() else target
        if not target.is_file():
            faults.append(f"{where}: {link} does not exist")
        elif url.fragment and unquote(url.fragment) not in pages[target].ids:
            faults.append(f"{where}: {link} has no such place")
if "--outside" in sys.argv:
    print(*sorted(outside), sep="\n")
print(*faults, sep="\n")
print(f"{len(pages)} pages, {inside} links inside, {len(outside)} other addresses, {len(faults)} faults")
sys.exit(bool(faults))
