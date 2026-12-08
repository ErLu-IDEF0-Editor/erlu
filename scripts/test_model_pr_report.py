"""Regression tests for the Python/Git boundary; no Rust build required."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import model_pr_report as review


class ModelReviewTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        old_cwd = os.getcwd()
        os.chdir(self.tmp.name)
        self.addCleanup(os.chdir, old_cwd)
        self.git('init', '-q')
        self.git('config', 'user.name', 'Test')
        self.git('config', 'user.email', 'test@example.invalid')
        self.commit('initial')
        self.base = self.git('rev-parse', 'HEAD')
        self.cli = str(Path('fake-cli').resolve())
        Path(self.cli).write_text('#!' + sys.executable + '\n' + '''
import json, sys, pathlib, os, signal
args = sys.argv[1:]
assert args[:2] == ['validate', '--json']
model = pathlib.Path(args[2]).read_text()
if model == 'crash':
    print('panic', file=sys.stderr, flush=True)
    os.kill(os.getpid(), signal.SIGTERM)
if model == 'empty': sys.exit(1)
if model == 'broken':
    print('{'); sys.exit(0)
if model == 'shape':
    print('[]'); sys.exit(0)
if model == 'unknown': sys.exit(7)
if model == 'loaderror':
    print(json.dumps({'error': {'message': 'cannot read ' + args[2]}})); sys.exit(2)
if '--base' in args:
    assert args[3] == '--base'
    previous = pathlib.Path(args[4]).read_text()
else:
    previous = model
bad = model == 'invalid'
diagram = {'diagram': 7, 'node': 'A0'}
print(json.dumps({'diagrams': [diagram], 'changed_diagrams': [dict(diagram, change='modified', objects=[{'id': 13, 'kind': 'modified', 'object': 'block'}])] if previous != model else [], 'diagnostics': [{'code':'block_name','diagram':7,'object':13,'severity':'error'}] if bad else [], 'errors': int(bad)}))
sys.exit(int(bad))
''')
        Path(self.cli).chmod(0o755)

    def git(self, *args):
        return subprocess.check_output(['git', *args], text=True).strip()

    def commit(self, message):
        self.git('add', '-A')
        self.git('commit', '-qm', message, '--allow-empty')

    def baseline(self, **files):
        for name, content in files.items():
            Path(name).write_text(content)
        self.commit('base')
        self.base = self.git('rev-parse', 'HEAD')

    def run_review(self):
        self.commit('head')
        code, report = review.report(self.cli, self.base, self.git('rev-parse', 'HEAD'))
        return code, report['files']

    def test_modified(self):
        self.baseline(**{'a.idef0': 'valid'})
        Path('a.idef0').write_text('invalid')
        code, (entry,) = self.run_review()
        self.assertEqual(code, 1)
        self.assertEqual(entry['changed_diagrams'][0]['diagram'], 7)
        self.assertEqual(entry['changed_diagrams'][0]['objects'][0]['id'], 13)
        self.assertEqual(entry['diagnostics'][0]['code'], 'block_name')
        self.assertEqual(entry['diagnostics'][0]['object'], 13)

    def test_add_and_remove(self):
        self.baseline(**{'old.idef0': 'invalid'})
        Path('old.idef0').unlink()
        Path('new.idef0').write_text('valid')
        code, entries = self.run_review()
        self.assertEqual(code, 0)
        by_name = {e['file']: e for e in entries}
        self.assertEqual(by_name['new.idef0']['changed_diagrams'][0]['change'], 'added')
        removed = by_name['old.idef0']
        self.assertEqual(removed['changed_diagrams'][0]['change'], 'removed')
        self.assertNotIn('diagnostics', removed)
        self.assertNotIn('errors', removed)

    def test_rename_and_extension_boundary(self):
        self.baseline(**{'a.idef0': 'valid', 'b.idef0': 'invalid', 'c.txt': 'other'})
        self.git('mv', 'a.idef0', 'новая модель.idef0')
        self.git('mv', 'b.idef0', 'b.txt')
        self.git('mv', 'c.txt', 'c.idef0')
        code, entries = self.run_review()
        self.assertEqual(code, 0)
        by_name = {e['file']: e for e in entries}
        renamed = by_name['новая модель.idef0']
        self.assertEqual(renamed['previous_file'], 'a.idef0')
        self.assertEqual(renamed['changed_diagrams'], [])
        self.assertEqual(by_name['b.idef0']['changed_diagrams'][0]['change'], 'removed')
        self.assertEqual(by_name['c.idef0']['changed_diagrams'][0]['change'], 'added')

    def test_failures_preserve_other_entries(self):
        for name in ('empty', 'broken', 'shape', 'crash', 'unknown', 'loaderror', 'valid'):
            Path(name + '.idef0').write_text(name)
        code, entries = self.run_review()
        self.assertEqual(code, 2)
        by_name = {e['file']: e for e in entries}
        for name in ('empty', 'broken', 'shape', 'crash', 'unknown'):
            self.assertEqual(by_name[name + '.idef0']['error']['code'], 'cli_failure')
        self.assertLess(by_name['crash.idef0']['error']['returncode'], 0)
        self.assertIn('panic', by_name['crash.idef0']['error']['stderr'])
        self.assertEqual(by_name['loaderror.idef0']['error']['message'], 'cannot read loaderror.idef0')
        self.assertEqual(by_name['valid.idef0']['errors'], 0)

    def test_removed_broken_model_fails_closed(self):
        self.baseline(**{'bad.idef0': 'crash'})
        Path('bad.idef0').unlink()
        code, (entry,) = self.run_review()
        self.assertEqual(code, 2)
        self.assertEqual(entry['error']['code'], 'cli_failure')

    def test_missing_cli(self):
        Path('a.idef0').write_text('valid')
        self.cli += '-missing'
        code, (entry,) = self.run_review()
        self.assertEqual(code, 2)
        self.assertEqual(entry['error']['code'], 'cli_failure')


if __name__ == '__main__':
    unittest.main()
