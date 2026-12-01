#!/usr/bin/env python3
"""Round-trip and fail-closed checks for the Polars asset converter."""
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import numpy as np

from npz_parquet import convert_one, numeric_series, read_members, read_parquet_members


from verify_npz_parquet import verify


class ParquetAssetsTest(unittest.TestCase):
    def test_multidimensional_types_and_opaque_objects_round_trip(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, target = Path(tmp) / "in.npz", Path(tmp) / "out.parquet"
            values = np.asfortranarray(np.arange(24, dtype=np.uint16).reshape(2, 3, 4))
            np.savez_compressed(source, values=values, mask=np.array([[True, False]]), opaque=np.array([{"x": 1}], dtype=object))
            info = convert_one(source, target, 3)
            self.assertEqual(info["members"], 3)
            self.assertEqual(read_parquet_members(target), read_members(source))
            series, shape = numeric_series(target, "values.npy")
            self.assertEqual(shape, (2, 3, 4))
            np.testing.assert_array_equal(series.to_numpy().reshape(shape), values)
            with self.assertRaises(ValueError):
                numeric_series(target, "opaque.npy")
            with self.assertRaises(ValueError):
                numeric_series(target, "absent.npy")

    def test_failed_batch_can_retry_without_cleaning_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source, target = root / "source", root / "output"
            source.mkdir()
            np.savez(source / "a.npz", x=np.arange(3))
            (source / "b.npz").write_bytes(b"bad zip")
            cmd = [sys.executable, Path(__file__).with_name("npz_parquet.py"), source, target, "--workers", "1"]
            result = subprocess.run(cmd, capture_output=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(list(root.iterdir()), [source])
            (source / "b.npz").write_bytes((source / "a.npz").read_bytes())
            subprocess.run(cmd, check=True)
            records = json.loads((target / "manifest.json").read_text())["archives"]
            self.assertEqual([r["source"] for r in records], ["a.npz", "b.npz"])
            self.assertTrue((target / records[0]["output"]).samefile(target / records[1]["output"]))

    def test_audit_detects_missing_record_and_wrong_payload(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, target = Path(tmp) / 'source', Path(tmp) / 'target'
            source.mkdir()
            np.savez(source / 'x.npz', x=np.arange(3))
            subprocess.run([sys.executable, Path(__file__).with_name('npz_parquet.py'), source, target], check=True)
            self.assertEqual(verify(source, target), 1)
            path = target / 'manifest.json'
            manifest = json.loads(path.read_text())
            path.write_text(json.dumps({**manifest, 'archives': []}))
            with self.assertRaisesRegex(ValueError, 'manifest source'):
                verify(source, target)
            other = Path(tmp) / 'other.npz'
            np.savez(other, x=np.arange(3)[::-1])
            info = convert_one(other, target / 'x.npz.parquet', 15)
            manifest['archives'][0]['output_bytes'] = info['output_bytes']
            path.write_text(json.dumps(manifest))
            with self.assertRaisesRegex(ValueError, 'member mismatch'):
                verify(source, target)

    def test_rejects_invalid_archives(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "bad.npz"
            source.write_bytes(b"not an archive")
            with self.assertRaises(Exception):
                convert_one(source, Path(tmp) / "out.parquet", 3)


if __name__ == "__main__":
    unittest.main()
