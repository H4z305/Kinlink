"""Build the trusted optional WSL appliance beside the executable, never in a shared tree."""
import hashlib, io, os, pathlib, subprocess, sys, tarfile, tempfile, urllib.request

# Pinned: IMAGE_SHA256 depends on the compiler. Go fetches this toolchain itself (checksum database verified).
GO = "go1.26.12"
app = pathlib.Path(__file__).resolve().parents[1]
out = app / "target" / ("installer/release" if "--installer" in sys.argv else "debug")
out.mkdir(parents=True, exist_ok=True)
base = app / "target/alpine-minirootfs-3.23.8-x86_64.tar.gz"
sha = "56e2810205c17a5dff78cdd7b2c2af4ccdef16f18d765d5bb0f527438b136676"
if not base.exists():
    url = "https://dl-cdn.alpinelinux.org/alpine/v3.23/releases/x86_64/" + base.name
    with urllib.request.urlopen(url, timeout=45) as response:
        data = response.read(4000000)
    if hashlib.sha256(data).hexdigest() != sha:
        sys.exit(f"The Alpine download does not match its pinned hash. What to do: try again later. If it keeps failing, do not repin; check {url} by hand.")
    base.write_bytes(data)
data = base.read_bytes()
if hashlib.sha256(data).hexdigest() != sha:
    sys.exit(f"The cached Alpine image is damaged. What to do: delete {base} and run this again.")
with tempfile.TemporaryDirectory(dir=out) as tmp:
    guard = pathlib.Path(tmp)/"guard"
    try:
        subprocess.run(["go","build","-trimpath","-buildvcs=false","-ldflags=-s -w","-o",guard,app/"src/sandbox/guest.go"],
                       env=dict(os.environ, GOOS="linux", GOARCH="amd64", GOAMD64="v1", CGO_ENABLED="0", GOFLAGS="",
                                GOWORK="off", GOEXPERIMENT="", GOTOOLCHAIN=GO), check=True)
    except (OSError, subprocess.CalledProcessError) as err:
        sys.exit(f"Could not build the sandbox guard with {GO} ({err}). What to do: install any Go 1.21 or later and go online once, so it can fetch {GO} itself.")
    image = pathlib.Path(tmp)/"kinlink-box.tar"
    with tarfile.open(fileobj=io.BytesIO(data)) as src, tarfile.open(image,"w") as dst:
        def add(name, buf=b"", mode=0o644, kind=tarfile.REGTYPE, uid=0):
            t = tarfile.TarInfo(name)
            t.type, t.size, t.mode, t.uid, t.gid = kind, len(buf), mode, uid, uid
            dst.addfile(t, io.BytesIO(buf))
        for m in src:
            if m.name not in ("etc/wsl.conf","./etc/wsl.conf"):
                dst.addfile(m, src.extractfile(m) if m.isfile() else None)
        add("etc/wsl.conf", b"[automount]\nenabled=false\nmountFsTab=false\n[interop]\nenabled=false\nappendWindowsPath=false\n[network]\ngenerateResolvConf=false\n[boot]\nsystemd=false\n")
        for d in ("box","box/bin","box/lib","box/home","box/dev","box/clean"):
            add(d,mode=0o755,kind=tarfile.DIRTYPE)
        for d in ("box/home/worker","box/tmp"):
            add(d,mode=0o700,kind=tarfile.DIRTYPE,uid=65534)
        for name in ("bin/busybox","lib/ld-musl-x86_64.so.1"):
            add("box/"+name,src.extractfile("./"+name).read(),0o755)
        for name in "sh ash cat cp mv rm mkdir ls pwd env id echo printf grep wc sed awk touch test chmod sleep ln readlink head tail sort cut tr true false date find diff wget sha256sum du".split():
            t=tarfile.TarInfo("box/bin/"+name)
            t.type,t.linkname,t.mode=tarfile.SYMTYPE,"busybox",0o755
            dst.addfile(t)
        add("box/clean/settings.json",b"{}")
        add("box/clean/mcp.json",b'{"mcpServers":{}}')
        add("guard",guard.read_bytes(),0o755)
        add("box/guard",guard.read_bytes(),0o755)
    digest = hashlib.sha256(image.read_bytes()).hexdigest()
    if f'const IMAGE_SHA256: &str = "{digest}";' not in (app/"src/sandbox/wsl.rs").read_text("utf8"):
        sys.exit(f"""Sandbox image mismatch: built {digest} with {GO} and Python {sys.version.split()[0]}.
What to do: if src/sandbox/guest.go or this script changed on purpose, review the change and set IMAGE_SHA256 in
src/sandbox/wsl.rs to the value above. If nothing here changed, a build tool did: run scripts/check-tools.ps1.""")
    print("Kinlink image",digest)
    image.replace(out/image.name)

