"""Writes the third-party notices from the packages that really end up in the Windows program.
Usage: python scripts/third-party.py OUTPUT. Reads Cargo's own list and the licence files of the downloaded packages;
nothing is fetched."""
import collections, importlib.util, json, pathlib, re, subprocess, sys

app = pathlib.Path(__file__).resolve().parents[1]
target = "x86_64-pc-windows-msvc"
cargo = lambda *a: subprocess.run(["cargo", *a], cwd=app, check=True, capture_output=True, encoding="utf-8").stdout
tree = cargo("tree", "--locked", "--offline", "-p", "kinlink", "-p", "kinlink-core", "--target", target, "-e", "normal",
             "--prefix", "none", "--format", "{p}")
used = {tuple(m.groups()) for m in re.finditer(r"^(\S+) v(\S+)", tree, re.M)}
packages = json.loads(cargo("metadata", "--locked", "--offline", "--format-version", "1", "--filter-platform", target))["packages"]
rows, texts, missing = [], collections.defaultdict(list), []
for p in sorted(packages, key=lambda p: (p["name"], p["version"])):
    if (p["name"], p["version"]) not in used or p["source"] is None:
        continue
    name = f'{p["name"]} {p["version"]}'
    licence = p["license"] or "see its licence file"
    rows.append(f'| {p["name"]} | {p["version"]} | {licence} | {p["repository"] or "https://crates.io/crates/" + p["name"]} |')
    folder = pathlib.Path(p["manifest_path"]).parent
    files = [f for f in sorted(folder.iterdir()) if f.is_file() and re.match(r"(?i)(licen[cs]e|copying|notice|unlicense)", f.name)]
    if not files:
        missing.append(name)
    for f in files:
        text = f.read_text("utf-8", "replace").replace("\r\n", "\n").strip()
        # An address in a copyright line is not needed to credit someone.
        text = re.sub(r"\s*[<(][^<>()\s]+@[^<>()\s]+[>)]", "", text)
        text = re.sub(r"[\w.+-]+@[\w-]+(?:\.[\w-]+)+", "", text)
        texts[text].append(name)
if len(rows) < 100:
    sys.exit("The package list looks wrong.")
# The packages in the sandbox image, from the image's own database.
spec = importlib.util.spec_from_file_location("sandbox_source", app / "scripts/sandbox-source.py")
source = importlib.util.module_from_spec(spec)
spec.loader.exec_module(source)
if not source.BASE.exists():
    sys.exit("Run scripts/prepare-sandbox.py first: the notices list what is inside its image.")
image = "\n".join(f"| {p} | {v} | {lic} | {o} at {c[:12]} |" for p, v, lic, o, c in source.packages())
go = pathlib.Path(subprocess.run(["go", "env", "GOROOT"], check=True, capture_output=True, encoding="utf-8").stdout.strip())
gpl = (app / "installer/licences/GPL-2.0.txt").read_text("utf-8").strip()
nsis = (app / "installer/licences/NSIS.txt").read_text("utf-8").strip()
bsd = (go / "LICENSE").read_text("utf-8").strip()
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""
lint = (app / "desktop/ui/NotoKufiArabic-OFL.txt").read_text("utf-8").strip()
out = [f"""# Third-party notices

Kinlink includes the work below. This file is written by `scripts/third-party.py` from the exact versions in `Cargo.lock` that are built into the Windows program. Each part keeps its own licence.

## Shipped beside the Rust packages

| Part | Where | Licence | Source |
|---|---|---|---|
| Noto Kufi Arabic | the window's Arabic font | OFL-1.1, text below | https://github.com/notofonts/arabic |
| qrcode-generator | `desktop/ui/qr.js` | MIT, text below | https://github.com/kazuhikoarase/qrcode-generator |
| Alpine Linux 3.23.8 minimal root filesystem | the optional sandbox, `kinlink-box.tar` | several, mainly MIT and GPL-2.0-only | https://dl-cdn.alpinelinux.org/alpine/v3.23/releases/x86_64/ |
| noble-curves and noble-hashes | the relay that *Make my relay* uploads, `relay-worker/relay.js` | MIT, text below | https://github.com/paulmillr/noble-curves and https://github.com/paulmillr/noble-hashes |
| Go runtime | the sandbox's small guard program | BSD-3-Clause, text below | https://go.dev |
| NSIS | the installer and uninstaller | zlib/libpng, and CPL-1.0 with an exception for its LZMA module, text below | https://nsis.sourceforge.io |

### Inside the sandbox image

| Package | Version | Licence | Alpine recipe |
|---|---|---|---|
{image}

**Source of the GPL programs.** BusyBox and the other GPL and MPL programs in this list are separate programs, run inside the optional sandbox. Their complete source, with Alpine's patches and build recipes, is published with every Kinlink release as `Kinlink-sandbox-source.zip`, on the same page as the installer: https://github.com/H4z305/Kinlink/releases. The licence text is below.

Kinlink does not change the Alpine packages. `scripts/prepare-sandbox.py` shows how the image is put together, from a download with a fixed checksum.

## Rust packages ({len(rows)})

| Package | Version | Licence | Source |
|---|---|---|---|
"""+"\n".join(rows), "\n## Licence texts\n"]
if missing:
    out.append("These packages name their licence but ship no licence file: " + ", ".join(missing) + ".\n")
for text, names in sorted(texts.items(), key=lambda t: (-len(t[1]), t[1])):
    out.append(f"### {', '.join(names)}\n\n~~~text\n{text.replace('~~~', '~ ~ ~')}\n~~~\n")
out.append(f"### Noto Kufi Arabic\n\n~~~text\n{lint}\n~~~\n")
out.append(f"### qrcode-generator\n\n~~~text\nCopyright (c) 2009 Kazuhiko Arase\n\n{MIT}\n~~~\n")
out.append(f"### noble-curves and noble-hashes\n\n~~~text\nCopyright (c) 2022 Paul Miller (https://paulmillr.com)\n\n{MIT}\n~~~\n")
out.append(f"### musl\n\n~~~text\nCopyright (c) 2005-2020 Rich Felker, et al.\n\n{MIT}\n~~~\n")
out.append(f"### Go\n\n~~~text\n{bsd}\n~~~\n")
out.append(f"### NSIS\n\n~~~text\n{nsis}\n~~~\n")
out.append(f"### GNU General Public License, version 2 (programs in the sandbox image)\n\n~~~text\n{gpl}\n~~~\n")
pathlib.Path(sys.argv[1]).write_text("\n".join(out), "utf-8", newline="\n")
print(f"{len(rows)} packages, {len(texts)} licence texts, {len(missing)} without a file")
