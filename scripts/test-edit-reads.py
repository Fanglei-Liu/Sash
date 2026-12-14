"""Check the optional editor's bounded source reads on real file handles."""
from hashlib import sha256
import os
from pathlib import Path
import runpy
import tempfile
import unittest

editor = runpy.run_path(str(Path(__file__).with_name("sash-edit.py")))
original, Stop, limit = (editor[key] for key in ("original", "Stop", "MAX_FILE"))


class ReadProbe:
    """Change the file between the size observation and the unbuffered read."""

    def __init__(self, stream, change=None):
        self.stream = stream
        self.seek = stream.seek
        self.fileno = stream.fileno
        self.change = change
        self.requests = []

    def read(self, size):
        self.requests.append(size)
        if self.change is not None:
            self.stream.write(self.change)
            self.stream.truncate()
            self.stream.seek(0)
        return self.stream.read(size)


class EditorReadTests(unittest.TestCase):
    def source(self, data, change=None):
        stream = tempfile.NamedTemporaryFile(mode="w+b", buffering=0)
        self.addCleanup(stream.close)
        stream.write(data)
        info = os.fstat(stream.fileno())
        return ReadProbe(stream, change), info, {"before_sha256": sha256(data).hexdigest()}

    def test_read_one_byte_beyond_observed_size(self):
        for data in (b"", b"small\r\n", b"x" * limit):
            with self.subTest(size=len(data)):
                probe, info, item = self.source(data)
                self.assertEqual(original(probe, info, item), data)
                self.assertEqual(probe.requests, [len(data) + 1])

    def test_oversized_file_rejected_before_read(self):
        probe, info, item = self.source(b"small")
        probe.stream.truncate(limit + 1)
        with self.assertRaisesRegex(Stop, "original_changed"):
            original(probe, info, item)
        self.assertEqual(probe.requests, [])

    def test_growth_short_read_and_same_length_change_are_rejected(self):
        for changed in (b"abcd", b"ab", b"abd"):
            with self.subTest(changed=changed):
                probe, info, item = self.source(b"abc", changed)
                with self.assertRaisesRegex(Stop, "original_changed"):
                    original(probe, info, item)
                self.assertEqual(probe.requests, [4])


if __name__ == "__main__":
    unittest.main()
