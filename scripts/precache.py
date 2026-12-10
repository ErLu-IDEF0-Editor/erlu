#!/usr/bin/env python3
"""Generate a deployment-specific offline asset list and cache key."""
import hashlib
import json
import os
from pathlib import Path

root = Path(os.environ.get('TRUNK_STAGING_DIR', 'dist/web')).resolve()
# The web worker loads the jco bindings and their core modules. The original
# components are still published for use by the desktop host.
components = set()
for path in (root / 'plugins').glob('*/plugin.json'):
    manifest = json.loads(path.read_text())
    if manifest.get('web') and manifest.get('component'):
        components.add((path.parent / manifest['component']).resolve())

files = sorted(path for path in root.rglob('*') if path.is_file()
               and path.name not in {'sw.js', 'precache.json'}
               and path.relative_to(root).parts[0] != 'language-packs'
               and path not in components)
entries = ['./'] + ['./' + path.relative_to(root).as_posix() for path in files]
version_file = root / 'version.json'
if version_file.exists():
    version = json.loads(version_file.read_text())['version']
    entries += [f'./startup.js?v={version}', f'./runtime.js?v={version}']

precache = json.dumps(entries)
digest = hashlib.sha256(precache.encode())
for path in files:
    digest.update(hashlib.sha256(path.read_bytes()).digest())
(root / 'precache.json').write_text(precache)
worker = root / 'sw.js'
worker.write_text(worker.read_text().replace('erlu-0.1.0', f'erlu-{digest.hexdigest()[:16]}'))
