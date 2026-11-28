import contextlib
import io
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from scripts import promote_enemy_sheets as promote


class PromotionTests(unittest.TestCase):
    def test_replacement_and_dry_run_preserve_ids_and_refresh_hashes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            dest = root / 'v2'
            dest.mkdir()
            source = root / 'sheets'
            source.mkdir()
            ledger = root / 'ledger.md'
            names = [f'wolf-{kind}.{ext}' for kind in ('status', 'attack') for ext in ('png', 'tsx')]
            rows = []
            for i, name in enumerate(names, 1):
                (source / name).write_bytes(b'new ' + name.encode())
                # Reproduce deleted assets with retained ledger rows.
                rows.append(f'| ALI-{i:04} | original origin | `v2/{name}` | `{"a" * 64}` | original description |')
            original = '## Home-grown assets (MIT)\n' + '\n'.join(rows) + '\n## Other\nuntouched\n'
            ledger.write_text(original)
            with patch.multiple(promote, ROOT=root, V2=dest, LEDGER=ledger), contextlib.redirect_stdout(io.StringIO()):
                def run(*flags):
                    with patch('sys.argv', ['promote', 'wolf', str(source), *flags]):
                        promote.main()
                with self.assertRaisesRegex(SystemExit, 'ledger already'):
                    run()
                run('--force', '--dry-run')
                self.assertEqual(ledger.read_text(), original)
                self.assertEqual(list(dest.iterdir()), [])
                run('--force')
                updated = ledger.read_text()
                for i, name in enumerate(names, 1):
                    self.assertEqual((dest / name).read_bytes(), (source / name).read_bytes())
                    self.assertIn(f'ALI-{i:04}', updated)
                    self.assertIn(promote.sha(source / name), updated)
                self.assertEqual(updated.count('original origin'), 4)
                self.assertEqual(updated.count('original description'), 4)
                self.assertTrue(updated.endswith('## Other\nuntouched\n'))
                with self.assertRaisesRegex(SystemExit, 'already in v2'):
                    run()
                run('--force')
                self.assertEqual(ledger.read_text(), updated)


if __name__ == '__main__':
    unittest.main()
