"""Bundle the release files directly after the Rust setup executable."""
import modules,json,io,struct,hashlib
import shutil, sys, zipfile
from pathlib import Path

def build(setup):
    release = Path("target/release")
    dest = Path("public") / setup
    files = [Path("DeckManager.exe"), Path("DeckManager.ico"), Path("LICENSE"), Path("NOTICE.txt"), Path("THIRD_PARTY.md")]
    files += [p for p in modules.files() if modules.group(p)=="core"]
    temp = dest.with_suffix(".part")
    shutil.copyfile(release / "setup.exe", temp)
    core=io.BytesIO()
    with zipfile.ZipFile(core, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=5) as z:
        z.write(release / "register.exe", "register.exe")
        for p in files:
            if not p.resolve().is_relative_to(Path.cwd().resolve()):
                raise ValueError(p)
            z.write(p, p.as_posix())
    with temp.open("ab") as f:
        start=f.tell()
        f.write(core.getvalue())
        gap=8388608-16-f.tell()
        if gap<72:raise ValueError("Core too large")
        f.write(bytes(gap)+b'DMCORE01'+struct.pack('<II',start,core.tell()))
        for key,g in json.loads(Path('src/modules.json').read_text()).items():
            with Path('target/'+key+'.dmzip').open('rb') as part:
                if f.tell()!=g['offset'] or hashlib.file_digest(part,'sha256').hexdigest()!=g['sha']:raise ValueError(key)
                part.seek(0)
                shutil.copyfileobj(part,f)
    temp.replace(dest)

if __name__ == "__main__":
    build(sys.argv[1])
