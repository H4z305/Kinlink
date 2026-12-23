"""Collects the source of the copyleft programs inside the sandbox image, to publish beside the installer.
Usage: python scripts/sandbox-source.py OUTPUT.zip   (needs the internet: Alpine's own servers only)

The GPL asks whoever ships BusyBox and the like to offer the exact source from the same place. The image's package
database names each package and the commit it was built from, so this takes the build recipe and patches at that commit
and the original archives, and checks each archive against the SHA-512 in the recipe."""
import hashlib, io, pathlib, re, sys, tarfile, urllib.request, zipfile

app = pathlib.Path(__file__).resolve().parents[1]
BASE = app / "target/alpine-minirootfs-3.23.8-x86_64.tar.gz"
MIRRORS = ("https://distfiles.alpinelinux.org/distfiles/v3.23/", "https://distfiles.alpinelinux.org/distfiles/edge/")


def packages():
    """(package, version, licence, origin, commit) for everything in the image."""
    with tarfile.open(BASE) as tar:
        text = tar.extractfile("./lib/apk/db/installed").read().decode()
    for block in text.strip().split("\n\n"):
        d = dict(line.split(":", 1) for line in block.splitlines() if re.match(r"[PVLoc]:", line))
        yield d["P"], d["V"], d["L"], d["o"], d["c"]


def get(url, cap=80_000_000):
    with urllib.request.urlopen(url, timeout=60) as r:
        data = r.read(cap + 1)
    if len(data) > cap:
        sys.exit(f"Too large: {url}")
    return data


def main(out):
    if not BASE.exists():
        sys.exit("Run scripts/prepare-sandbox.py first: it downloads the image this describes.")
    wanted = sorted({(o, c) for _, _, lic, o, c in packages() if re.search(r"GPL|MPL", lic)})
    lines = ["Source of the GPL and MPL programs in Kinlink's sandbox image (Alpine Linux 3.23.8, unmodified).",
             "Each folder has Alpine's recipe and patches at the commit named in the image, and the original archives.", ""]
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for origin, commit in wanted:
            url = f"https://gitlab.alpinelinux.org/alpine/aports/-/archive/{commit}/aports-{commit}.tar.gz?path=main/{origin}"
            have = {}
            with tarfile.open(fileobj=io.BytesIO(get(url))) as tar:
                for m in tar:
                    if m.isfile():
                        have[m.name.split(f"/main/{origin}/", 1)[1]] = tar.extractfile(m).read()
            recipe = have["APKBUILD"].decode()
            sums = re.findall(r"^([0-9a-f]{128})\s+(\S+)$", recipe, re.M)
            if not sums:
                sys.exit(f"No checksums in the recipe of {origin}")
            for digest, name in sums:
                if name not in have:
                    for mirror in MIRRORS:
                        try:
                            have[name] = get(mirror + name)
                            break
                        except OSError:
                            continue
                if hashlib.sha512(have.get(name, b"")).hexdigest() != digest:
                    sys.exit(f"{origin}: {name} is missing or does not match its checksum")
            for name, data in sorted(have.items()):
                z.writestr(f"{origin}/{name}", data)
            lines.append(f"{origin}: aports commit {commit}, {len(have)} files, every archive checked")
        z.writestr("README.txt", "\n".join(lines) + "\n")
    print("\n".join(lines[3:]))
    print(f"{out}: {pathlib.Path(out).stat().st_size / 1e6:.1f} MB")


if __name__ == "__main__":
    main(sys.argv[1])
