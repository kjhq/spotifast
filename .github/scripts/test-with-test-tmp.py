import os
from pathlib import Path
import subprocess
import unittest

SCRIPT = Path(__file__).with_name("with-test-tmp.sh")


def run(*command):
    return subprocess.run([SCRIPT, *command], capture_output=True, text=True)


class WithTestTmpTest(unittest.TestCase):
    def test_leftovers_are_deleted_and_the_exit_code_is_kept(self):
        for code in (0, 7):
            result = run("sh", "-c", 'mkdir -p "$TMPDIR/left/over"; echo "$TMPDIR"; exit "$1"', "sh", str(code))
            folder = result.stdout.strip()
            self.assertEqual(result.returncode, code)
            self.assertNotIn(folder, ("", os.environ.get("TMPDIR")))
            self.assertFalse(os.path.exists(folder))

    def test_the_path_leaves_room_for_a_unix_socket(self):
        self.assertLess(len(run("printenv", "TMPDIR").stdout.strip()), 20)

    def test_arguments_with_spaces_arrive_whole(self):
        self.assertEqual(run("printf", "%s|", "a b", "c").stdout, "a b|c|")

    def test_no_command_is_an_error(self):
        self.assertEqual(run().returncode, 2)


if __name__ == "__main__":
    unittest.main()
