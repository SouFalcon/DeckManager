"""Promote signed Windows packages only. Never run downloaded executables."""
import base64
import hashlib
import json
import re
import subprocess
import tempfile
import time
from pathlib import Path

SITE = 'https://deckmanager.erupsy.com/updates/'
REPO = 'SouFalcon/DeckManager'
KEY = Path(__file__).resolve().parents[1] / 'release-tools/publisher.pub'
CORE = 8388608
VERSION = r'(?:0|[1-9][0-9]{0,7})(?:\.(?:0|[1-9][0-9]{0,7})){2}'


def number(version):
    if not re.fullmatch(VERSION, version):
        raise ValueError('Invalid version')
    return tuple(map(int, version.split('.')))


def download(name, dest, limit):
    subprocess.run(['curl', '-q', '-fsSL', '--max-redirs', '4', '--proto-redir', '=https',
                    '--user-agent', 'DeckManager-ReleaseSync/1.0 (+https://github.com/SouFalcon/DeckManager)',
                    '--write-out', 'HTTP %{response_code} %{content_type} bytes=%{size_download} redirects=%{num_redirects}\n',
                    '--proto', '=https', '--retry', '2',
                    '--max-time', '600', '--max-filesize', str(limit),
                    '-H', 'Cache-Control: no-cache', '-o', dest, SITE + name], check=True)


def download_json(folder, name, limit):
    dest = folder / name
    # The panel sometimes serves an HTML page with HTTP 200, bypassing curl --retry.
    for delay in (5, 15, 45, None):
        download(name, dest, limit)
        body = dest.read_bytes()
        try:
            return json.loads(body)
        except (json.JSONDecodeError, UnicodeDecodeError) as exc:
            reason = 'HTML instead of JSON' if body.lstrip().startswith(b'<') else 'invalid JSON'
            message = f'{name}: {reason} ({len(body)} bytes)'
            if delay is None:
                raise ValueError(message) from exc
            print(f'{message}, retrying in {delay}s', flush=True)
            time.sleep(delay)


def check_signature(folder, message, raw):
    if len(raw) != 64:
        raise ValueError('Invalid signature length')
    def integer(data):
        data = data.lstrip(b'\0') or b'\0'
        if data[0] >= 128:
            data = b'\0' + data
        return bytes([2, len(data)]) + data
    pair = integer(raw[:32]) + integer(raw[32:])
    sig = folder / 'signature'
    sig.write_bytes(bytes([48, len(pair)]) + pair)
    key = folder / 'key.der'
    blob = KEY.read_bytes()
    if len(blob) != 72 or blob[:8] != b'ECS1 \0\0\0':
        raise ValueError('Invalid publisher key')
    key.write_bytes(bytes.fromhex('3059301306072a8648ce3d020106082a8648ce3d03010703420004') + blob[8:])
    subprocess.run(['openssl', 'dgst', '-sha256', '-keyform', 'DER', '-verify', key,
                    '-signature', sig], input=message.encode(), check=True)


def validate(folder, m):
    v, digest = m['version'], m['sha256']
    number(v)
    if set(m) != {'version','sha256','signature'} or not re.fullmatch('[a-f0-9]{64}', digest):
        raise ValueError('Invalid manifest')
    check_signature(folder, f'DeckManager/windows-x64/{v}/{digest}',
                    base64.b64decode(m['signature'], validate=True))
    return v


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def extract(folder, m, setup):
    if digest(setup) != m['sha256']:
        raise ValueError('Setup hash mismatch')
    v = m['version']
    with setup.open('rb') as stream:
        data = stream.read(CORE)
    if len(data) != CORE or data[-88:-80] != b'DMSIGN01' or data[-16:-8] != b'DMCORE01':
        raise ValueError('Missing signed core')
    h = hashlib.sha256(data[:-88] + bytes(72) + data[-16:]).hexdigest()
    check_signature(folder, f'DeckManager/core/windows-x64/{v}/{h}', data[-80:-16])
    core = folder / f'DeckManager-{v}-Core.exe'
    core.write_bytes(data)
    return core


def gh(*args):
    return subprocess.check_output(['gh', *args], text=True).strip()


def release_notes(v, full_hash, core_hash):
    base = f'https://github.com/{REPO}/releases/download/v{v}/DeckManager-{v}'
    return (
        f'**[Baixar instalador leve para Windows · 8 MiB]({base}-Core.exe)**\n\n'
        'Escolha as ferramentas e confira o tamanho antes de instalar. '
        'O instalador baixa só os componentes necessários e requer internet. '
        'Para alterar a seleção depois, abra **Configurações → Ferramentas**.\n\n'
        f'[Instalador completo para uso offline]({base}-Setup.exe) · '
        'Os editores ArtCraft precisam de conexão.\n\n'
        f'SHA-256 do instalador leve (Core.exe) `{core_hash}`\n\n'
        f'SHA-256 do instalador completo (Setup.exe) `{full_hash}`'
    )


def promote(folder, m, releases):
    v = validate(folder, m)
    tag = 'v' + v
    stable = [number(r['tag_name'][1:]) for r in releases if not r['draft'] and
              not r['prerelease'] and re.fullmatch('v' + VERSION, r['tag_name'])]
    if number(v) <= max([(1,4,16)] + stable):
        print('No pending promotion:', v)
        return
    draft = next((r for r in releases if r['tag_name'] == tag), None)
    title = f'DeckManager {v} · Windows x64'
    if draft and (not draft['draft'] or draft['name'] != title or
                  draft['author']['login'] != 'github-actions[bot]'):
        raise ValueError('Existing release belongs to another publisher')
    setup = folder / f'DeckManager-{v}-Setup.exe'
    download(setup.name, setup, 1800000000)
    core = extract(folder, m, setup)
    manifest = folder / 'latest.json'
    manifest.write_text(json.dumps(m, sort_keys=True))
    files = [setup, core, manifest]
    if not draft:
        gh('release','create',tag,'--draft','--title',title,'--target','main',
           '--notes',release_notes(v, m['sha256'], digest(core)))
    gh('release','upload',tag,*files,'--clobber')
    records = json.loads(gh('api', f'repos/{REPO}/releases?per_page=100'))
    assets = next(r['assets'] for r in records if r['tag_name'] == tag and r['draft'])
    if {a['name']:a.get('digest') for a in assets} != {f.name:'sha256:'+digest(f) for f in files}:
        raise ValueError('Unexpected release assets or digest mismatch')
    gh('release','edit',tag,'--draft=false','--latest')
    print('Published', tag)


def main():
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        current = download_json(folder, 'latest.json', 16384)
        version = validate(folder, current)
        if number(version) <= (1,4,16):
            print('Waiting for next panel upload after 1.4.16')
            return
        items = download_json(folder, 'queue.json', 524288)
        items = [m for m in items if number(m['version']) < number(version)] + [current]
        releases = json.loads(gh('api', f'repos/{REPO}/releases?per_page=100'))
        for m in sorted(items, key=lambda x:number(x['version'])):
            if number(m['version']) > (1,4,16) and not any(
                    r['tag_name']=='v'+m['version'] and not r['draft'] for r in releases):
                promote(folder, m, releases)


if __name__ == '__main__':
    main()
