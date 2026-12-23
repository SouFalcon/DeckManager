import unittest
from unittest.mock import patch

import sync


class PanelSyncTests(unittest.TestCase):
    def run_sync(self, *responses):
        bodies = iter(responses)

        def download(name, dest, limit):
            self.requests.append(name)
            dest.write_bytes(next(bodies))

        self.requests = []
        with patch.object(sync, 'download', download), patch('time.sleep'), \
                patch.object(sync, 'validate', return_value='1.4.26') as validate, \
                patch.object(sync, 'gh', return_value='[]') as gh, \
                patch.object(sync, 'promote') as promote:
            self.gh = gh
            self.promote = promote
            sync.main()
            validate.assert_called_once()

    def test_recovers_from_html_on_both_endpoints(self):
        self.run_sync(b'<html>Unavailable</html>', b'{"version":"1.4.26"}',
                      b'<html>Unavailable</html>', b'[]')
        self.assertEqual(self.requests, ['latest.json'] * 2 + ['queue.json'] * 2)
        self.promote.assert_called_once()

    def test_persistent_html_stops_before_release_operations(self):
        with self.assertRaisesRegex(ValueError, 'latest[.]json.*HTML'):
            self.run_sync(*([b'<html>Unavailable</html>'] * 4))
        self.assertEqual(self.requests, ['latest.json'] * 4)
        self.gh.assert_not_called()
        self.promote.assert_not_called()
