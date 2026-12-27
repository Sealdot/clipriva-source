"""Offline tests of the mandatory Windows notice downloads."""
import io
import tempfile
import unittest
from pathlib import Path
from unittest.mock import call, patch
from urllib.error import HTTPError, URLError

import package


class NoticeTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.cache = Path(tmp.name)
        self.content = b"synthetic notice"
        self.expected = package.digest(self.content)
        self.open = self.enterContext(patch.object(package, "urlopen"))
        self.sleep = self.enterContext(patch.object(package.time, "sleep"))

    def fetch(self):
        return package.fetch(self.cache, package.BINDINGS, self.expected)

    @staticmethod
    def http(code):
        return HTTPError(package.BINDINGS, code, "synthetic", {}, None)

    def test_transient_errors_retry_same_source_then_use_verified_cache(self):
        self.open.side_effect = [self.http(503), URLError(TimeoutError()), TimeoutError(),
                                 io.BytesIO(self.content)]
        self.assertEqual(self.fetch(), self.content)
        self.assertEqual(self.fetch(), self.content)
        self.assertEqual(self.open.call_args_list, [call(package.BINDINGS, timeout=60)] * 4)
        self.assertEqual(self.sleep.call_args_list, [call(1), call(2), call(4)])

    def test_persistent_outage_propagates_after_four_attempts(self):
        self.open.side_effect = [self.http(503) for _ in range(4)]
        with self.assertRaises(HTTPError):
            self.fetch()
        self.assertEqual(self.open.call_count, 4)
        self.assertEqual(self.sleep.call_count, 3)
        self.assertEqual(list(self.cache.iterdir()), [])

    def test_permanent_http_error_is_not_retried(self):
        self.open.side_effect = self.http(404)
        with self.assertRaises(HTTPError):
            self.fetch()
        self.open.assert_called_once()
        self.sleep.assert_not_called()

    def test_mismatch_after_outage_stops_without_caching_or_retrying(self):
        self.open.side_effect = [self.http(503), io.BytesIO(b"wrong")]
        with self.assertRaisesRegex(ValueError, "source digest mismatch"):
            self.fetch()
        self.assertEqual(self.open.call_count, 2)
        self.assertEqual(list(self.cache.iterdir()), [])

    def test_corrupt_cache_is_fatal_without_network(self):
        (self.cache / self.expected).write_bytes(b"corrupt")
        with self.assertRaisesRegex(ValueError, "cache digest mismatch"):
            self.fetch()
        self.open.assert_not_called()


if __name__ == "__main__":
    unittest.main()
