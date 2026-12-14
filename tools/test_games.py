from contextlib import nullcontext
from pathlib import Path
import unittest
from unittest.mock import patch

import games
from games import trust

class HandoffTest(unittest.TestCase):
    def test_only_advertised_exit_values_reach_host_prompt(self):
        for mask in range(4):
            allowed = {c.status for c in games.CLIENTS if c.bit & mask}
            with patch("games.find") as find:
                for code in range(256):
                    if code not in allowed:
                        self.assertFalse(games.complete(code, mask))
                find.assert_not_called()
        self.assertEqual(games.arguments(0), [])
        with self.assertRaises(ValueError):
            games.arguments(4)

    def test_missing_publisher_wrong_client_and_unsigned_executable(self):
        client = games.RIOT
        for record in (
            {},
            {"publisher": client.publisher, "original": "unrelated.exe"},
            {"publisher": games.EPIC.publisher, "original": client.file},
        ):
            with (
                patch("games.trust.identity", return_value=record),
                self.assertRaises(trust.TrustError),
            ):
                trust.verify(Path(client.file), client.publisher, client.file)

    def test_failed_authentication_never_prompts_or_starts(self):
        with (
            patch("games.find", return_value=Path("test")),
            patch("games.trust.locked", return_value=nullcontext()),
            patch("games.trust.verify", side_effect=trust.TrustError("rejected")),
            patch("games.trust.confirm") as prompt,
            patch("games.subprocess.Popen") as start,
        ):
            with self.assertRaises(trust.TrustError):
                games.complete(games.RIOT.status, 1)
            prompt.assert_not_called()
            start.assert_not_called()

    def test_windows_confirmation_and_fixed_argument_vector(self):
        for client in games.CLIENTS:
            path = Path("Windows fixture") / client.file
            with (
                patch("games.find", return_value=path),
                patch("games.trust.locked", return_value=nullcontext()),
                patch("games.trust.verify") as verify,
                patch("games.trust.confirm") as confirm,
                patch("games.subprocess.Popen") as start,
            ):
                confirm.return_value = False
                self.assertTrue(games.complete(client.status, 3))
                verify.assert_called_once_with(path, client.publisher, client.file)
                start.assert_not_called()
                confirm.return_value = True
                self.assertTrue(games.complete(client.status, 3))
                start.assert_called_once_with([str(path)], cwd=path.parent, close_fds=True)

if __name__ == "__main__":
    unittest.main()
