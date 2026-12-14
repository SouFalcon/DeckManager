from pathlib import Path
import hashlib,json,zipfile
def group(p):
    key=p.as_posix().split('/')[1]
    if key=='runtime':
        if p.name=='ffprobe.exe':return 'probe'
        if p.name.startswith('ff'):return 'media'
        if p.name.startswith('node'):return 'video'
        return 'core'
    if key=='qpdf':return 'pdf'
    if key=='clamav':return 'av'
    if key.startswith('yt-dlp'):return 'video'
    if key in ['bin','models','upscayl-license.txt']:return 'ai'
    raise ValueError(p)
def files():
    for p in sorted(Path('engines').rglob('*')):
        if p.is_file() and not any(part.startswith(('clamav-backup-', '.deckmanager-', 'tmp.')) for part in p.parts) and p.name!='freshclam.dat':
            if not p.resolve().is_relative_to(Path.cwd().resolve()):raise ValueError(p)
            yield p
def handbrake():
    # Upstream archives are inputs to packaging only. No runtime downloader.
    archive=Path('target/handbrake-test.zip')
    source=Path('target/HandBrake-1.11.2-source.tar.bz2')
    for path,sha in [(archive,'80bfe8d5f5d11cc3ef76b834add3ed4e82dee6523ffeb435c283f88b1a21f09d'),(source,'12b046350f2422dc28783ff94229aff4ba5fe5e683431e057355d36163b2593a')]:
        with path.open('rb') as f:
            if hashlib.file_digest(f,'sha256').hexdigest()!=sha:
                raise ValueError(f'HandBrake checksum mismatch: {path}')
    out=Path('target/hb-component')
    out.mkdir(exist_ok=True)
    inputs=[source]
    with zipfile.ZipFile(archive) as z:
        for entry in ['HandBrakeCLI.exe','doc/LICENSE','doc/COPYING','doc/AUTHORS.markdown','doc/README.markdown','doc/NEWS.markdown','doc/THANKS.markdown']:
            dest=out/Path(entry).name
            dest.write_bytes(z.read(entry))
            inputs.append(dest)
    return inputs

def prepare():
    index={}
    component_files={}
    offset=8*1024*1024
    for name in ['media','video','ai','av','pdf','probe','premiere','pack','extract','crypto','drive','handbrake']:
        path=Path(f'target/{name}.dmzip')
        sources=[p for p in files() if group(p)==name]
        content=hashlib.sha256()
        if name=='handbrake':sources=handbrake()
        if name=='premiere':sources=[Path('target/release/premiere-engine.exe')]
        if name in ['pack','extract','crypto','drive']:sources=[Path('src/art/'+name+'.webp'),Path('src/profiles/'+name+'.json')]
        with zipfile.ZipFile(path,'w',zipfile.ZIP_DEFLATED,compresslevel=5) as z:
            for p in sources:
                arc=p.as_posix()
                if name=='handbrake':arc=f'engines/handbrake/1.11.2/{p.name}'
                if name=='premiere':arc='engines/premiere/current/premiere-engine.exe'
                if name in ['pack','extract','crypto','drive']:arc=f'engines/tools/{p.name}'
                # Stable identity across rebuilds, independent of timestamps and ZIP metadata.
                info=zipfile.ZipInfo(arc)
                info.compress_type=zipfile.ZIP_DEFLATED
                digest=hashlib.sha256()
                with z.open(info,'w') as dst,p.open('rb') as src:
                    while chunk:=src.read(1024*1024):
                        dst.write(chunk)
                        digest.update(chunk)
                if not arc.startswith('engines/clamav/database/'):
                    content.update(arc.encode()+b'\0'+digest.digest())
        component_files[name]=z.namelist()
        length=path.stat().st_size
        with path.open('rb') as f: digest=hashlib.file_digest(f,'sha256').hexdigest()
        index[name]=dict(content=content.hexdigest(),offset=offset,length=length,sha=digest,size=sum(p.stat().st_size for p in sources))
        offset+=length
    Path('src/component-files.json').write_text(json.dumps(component_files,indent=2))
    Path('src/modules.json').write_text(json.dumps(index,indent=2))
if __name__=='__main__':prepare()
