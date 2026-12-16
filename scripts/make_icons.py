#!/usr/bin/env python3
"""Builds assets/icons.ttf: a few outline glyphs cut out of Tabler Icons (MIT).
Needs `pip install fonttools`. Add a name to ICONS, run this script, then add the
matching constant to src/ui/icons.rs (the script prints the codepoints)."""
import io, json, re, tarfile, urllib.request
from fontTools import subset

ICONS = ["settings", "app-window", "folder-plus"]

meta = json.load(urllib.request.urlopen("https://registry.npmjs.org/@tabler/icons-webfont/latest"))
pkg = tarfile.open(fileobj=io.BytesIO(urllib.request.urlopen(meta["dist"]["tarball"]).read()))
css = pkg.extractfile("package/dist/tabler-icons.css").read().decode()
ttf = pkg.extractfile("package/dist/fonts/tabler-icons.ttf").read()
open("assets/LICENSE-tabler-icons", "wb").write(pkg.extractfile("package/LICENSE").read())

codes = {}
for name in ICONS:
    m = re.search(r"\.ti-%s:before\s*\{\s*content:\s*\"\\([0-9a-f]+)\"" % re.escape(name), css)
    codes[name] = int(m.group(1), 16)
    print(name, "U+%04X" % codes[name])

opts = subset.Options()
opts.layout_features = []
opts.notdef_outline = True
font = subset.load_font(io.BytesIO(ttf), opts)
sub = subset.Subsetter(opts)
sub.populate(unicodes=list(codes.values()))
sub.subset(font)
subset.save_font(font, "assets/icons.ttf", opts)
print("Tabler Icons", meta["version"])
