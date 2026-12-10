#!/usr/bin/env python3
"""Compose the project homepage and editor, then generate their offline cache."""
import os
import hashlib
import json
import re
from pathlib import Path
import runpy
import shutil
import subprocess

PROJECT = Path(__file__).resolve().parent.parent
root = Path(os.environ.get('TRUNK_STAGING_DIR', PROJECT / 'dist' / 'web'))
html = (root / 'index.html').read_text()
# Trunk's implicit initializer leaves failed imports/downloads on a permanent
# loading screen. Let our loader own download progress and startup failures.
pattern = r"<script type=\"module\">\s*import init, \* as bindings from '([^']+)';.*?module_or_path: '([^']+)'.*?</script>"
match = re.search(pattern, html, re.S)
if not match:
    raise SystemExit('Cannot locate Trunk WASM initializer')


def package_asset(directory, stem, suffix, data):
    digest = hashlib.sha256(data).hexdigest()[:16]
    path = directory / f'{stem}-{digest}{suffix}'
    (root / path).parent.mkdir(parents=True, exist_ok=True)
    (root / path).write_bytes(data)
    return {'url': f'./{path.as_posix()}', 'bytes': len(data)}


wasm_path = root / match[2]
wasm = {'url': match[2], 'bytes': wasm_path.stat().st_size}
if os.environ.get('TRUNK_PROFILE') == 'release':
    # Trunk has already named its output. Give the stripped bytes their own cache URL.
    data = subprocess.check_output(['wasm-tools', 'strip', '--delete', '^name$', '--', str(wasm_path)])
    stripped = package_asset(wasm_path.relative_to(root).parent, 'erlu', '_bg.wasm', data)
    if root / stripped['url'] != wasm_path:
        wasm_path.unlink()
    wasm = stripped

packs_dir = Path('language-packs')
catalogs = json.loads((PROJECT / 'assets/i18n.json').read_text())
packs = {
    'catalogs': {
        language: package_asset(packs_dir, language, '.json',
                                json.dumps(catalog, ensure_ascii=False, separators=(',', ':')).encode())
        for language, catalog in catalogs.items() if language != 'en'
    },
    'fonts': {
        name: package_asset(packs_dir, name, '.ttf', (PROJECT / 'assets/fonts' / filename).read_bytes())
        for name, filename in [('cjk', 'NotoSansSC.ttf'), ('hangul', 'ErluHangul.ttf')]
    },
}
loader = package_asset(Path('.'), 'language-packs', '.js', (PROJECT / 'web/language-packs.js').read_bytes())
version = hashlib.sha256((root / 'startup.js').read_bytes() + (root / 'runtime.js').read_bytes()
                         + json.dumps([packs, loader, wasm]).encode() + match[1].encode()).hexdigest()[:16]
assets = {'module':match[1], 'wasm':wasm['url'], 'bytes':wasm['bytes'],
          'runtime':f'./runtime.js?v={version}', 'version':version, 'languagePacks':packs,
          'languageLoader':loader['url']}
html = html[:match.start()] + '<script type="application/json" id="erlu-assets">' + json.dumps(assets) + '</script>' + html[match.end():]
# The loader owns the WASM request, including retries and download progress.
wasm_preload = rf'<link\b(?=[^>]*\brel="preload")(?=[^>]*\bhref="{re.escape(match[2])}")[^>]*>'
html = re.sub(wasm_preload, '', html)
html = html.replace('src="./startup.js"', f'src="./startup.js?v={version}"')
(root / 'editor.html').write_text(html)
(root / 'version.json').write_text(json.dumps({'version':version}))
shutil.copytree(PROJECT / 'web' / 'site', root, dirs_exist_ok=True)
runpy.run_path(str(PROJECT / 'scripts' / 'precache.py'), run_name='__main__')
