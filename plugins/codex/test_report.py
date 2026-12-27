"""Run from the Anchor root with python -B plugins/codex/test_report.py."""
import json
import os
import shutil
import socket
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).parent / "anchor-report" / "scripts" / "report.py"
RUN = "ax1-" + "a" * 32


def isolated(home):
    return dict(HOME=str(home), USERPROFILE=str(home), TEMP=str(home), TMP=str(home),
                TMPDIR=str(home), SYSTEMROOT=os.getenv("SYSTEMROOT", ""),
                CODEX_HOME=str(home / "codex"), ANCHOR_INBOX="", HERDR_PANE_ID="pane-1",
                CODEX_THREAD_ID="thread-2", CODEX_SESSION_ID="fallback", UNRELATED="not-for-report")


class Reports(unittest.TestCase):
    def test_remote_destination_and_identity(self):
        with tempfile.TemporaryDirectory(dir="target") as folder:
            home = Path(folder).resolve()
            script = home / "anchor-report" / "scripts" / "report.py"
            script.parent.mkdir(parents=True)
            shutil.copyfile(SCRIPT, script)
            (script.parents[1] / "REMOTE").touch()
            env = isolated(home)
            missing = dict(env, HERDR_PANE_ID="")
            rejected = subprocess.run([sys.executable, "-B", str(script), "--task", "42",
                                       "--summary", "进展", "--next", "核对", "--run-id", RUN,
                                       "--seq", "1", "--phase", "started"], env=missing,
                                      capture_output=True)
            self.assertNotEqual(rejected.returncode, 0)
            self.assertFalse((home / ".anchor").exists())
            for seq, phase, thread in [(1, "started", "thread-2"), (2, "progress", "fallback")]:
                if seq == 2:
                    del env["CODEX_THREAD_ID"]
                result = subprocess.run([sys.executable, "-B", str(script), "--task", "42",
                                         "--summary", "进展", "--next", "核对", "--run-id", RUN,
                                         "--seq", str(seq), "--phase", phase], env=env,
                                        capture_output=True, check=True)
                target = home / ".anchor" / "reports" / (result.stdout.decode().strip() + ".json")
                data = target.read_text(encoding="utf8")
                self.assertNotIn(env["UNRELATED"], data)
                self.assertEqual(json.loads(data)["identity"], dict(
                    host=socket.gethostname(), pane="pane-1", thread=thread))


    def test_legacy_and_bound(self):
        with tempfile.TemporaryDirectory(dir="target") as folder:
            def send(*args):
                return subprocess.run([sys.executable, "-B", str(SCRIPT), "--inbox", folder,
                                       "--task", "42", "--summary", "已接手", "--next", "核对",
                                       *args], capture_output=True, env=isolated(Path(folder).resolve()))

            self.assertEqual(send("--status", "进行中").returncode, 0)
            self.assertNotEqual(send("--run-id", RUN).returncode, 0)
            self.assertNotEqual(send("--run-id", "../bad", "--seq", "1",
                                     "--phase", "started").returncode, 0)
            self.assertNotEqual(send("--run-id", RUN, "--seq", "1",
                                     "--phase", "finished").returncode, 0)
            for seq, phase in enumerate(("started", "blocked", "progress", "finished"), 1):
                result = send("--run-id", RUN, "--seq", str(seq), "--phase", phase)
                self.assertEqual(result.returncode, 0, result.stderr)
                key = result.stdout.decode().strip()
                self.assertRegex(key, rf"^{RUN}\.{seq:010d}\.{phase}\.[0-9a-f]{{32}}$")
                row = json.loads((Path(folder) / (key + ".json")).read_text(encoding="utf8"))
                self.assertEqual(row["task_id"], 42)
                self.assertEqual(row["id"], key)
            self.assertEqual(len(list(Path(folder).iterdir())), 5)


if __name__ == "__main__":
    unittest.main()
