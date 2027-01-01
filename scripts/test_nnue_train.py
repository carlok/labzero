"""The trainer needs PyTorch, which the test image does not have. To run these:

    .venv-host-test/bin/python -m unittest scripts/test_nnue_train.py
"""
import contextlib
import importlib.util
import io
import os
import sys
import tempfile
import unittest
from unittest import mock

try:
    import numpy as np
    import torch
except ImportError:
    torch = None

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
# Stands in for `feed`: 5,000 positions in an order that the seed fixes. It fails
# in the epoch that the file `stop` names.
FEED = """#!{python}
import os, sys
import numpy as np
if sys.argv[1] == "count":
    print("1 00000000000000aa 5000")
    sys.exit()
epoch, skip = int(sys.argv[3]), int(sys.argv[4])
a = np.fromfile(r"{records}", dtype=np.uint8).reshape(-1, 68)
a = a[np.random.default_rng(epoch).permutation(len(a))][skip:]
stop = os.path.exists(r"{stop}") and epoch == 2
try:
    sys.stdout.buffer.write((a[:2500] if stop else a).tobytes())
    sys.stdout.flush()
except BrokenPipeError:
    os._exit(0)  # the reader has enough
sys.exit(stop)
"""


@unittest.skipIf(torch is None, "no PyTorch here")
class Training(unittest.TestCase):
    def setUp(self):
        spec = importlib.util.spec_from_file_location("nnue_train", os.path.join(HERE, "nnue-train.py"))
        self.t = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.t)
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = lambda name: os.path.join(folder.name, name)
        rng = np.random.default_rng(5)
        a = np.zeros(5000, dtype=self.t.REC)
        a["f"] = self.t.PAD
        a["f"][:, 0] = 320 + rng.integers(0, 64, 5000)  # the kings
        a["f"][:, 1] = 704 + rng.integers(0, 64, 5000)
        pawn = rng.integers(0, 2, 5000)  # one pawn, ours or theirs, decides the game
        a["f"][:, 2] = pawn * 384 + rng.integers(8, 56, 5000)
        a["cp"], a["n"], a["res"] = np.where(pawn, -150, 150), 3, np.where(pawn, 0, 2)
        a.tofile(self.path("records"))
        open(self.path("a.games"), "w").close()
        with open(self.path("feed"), "w") as fh:
            fh.write(FEED.format(python=sys.executable, records=self.path("records"), stop=self.path("stop")))
        os.chmod(self.path("feed"), 0o755)

    def run_it(self, *args):
        said = io.StringIO()
        with mock.patch.object(sys, "argv", ["nnue-train.py", *args]), contextlib.redirect_stdout(said):
            self.t.main()
        return said.getvalue()

    def train(self, out, *more):
        return self.run_it("--feed", self.path("feed"), "--games", self.path("*.games"), "--val", self.path("a.games"),
                           "--hidden", "8", "--epochs", "3", "--batch", "64", "--pool", "1000", "--device", "cpu",
                           "--save-minutes", "0", "--out", self.path(out), *more)

    def read(self, name):
        with open(self.path(name), "rb") as fh:
            return fh.read()

    def test_a_stopped_training_ends_with_the_same_network(self):
        said = self.train("whole.lzc")
        self.assertIn("steps=234", said)
        errors = [float(line.split("score ")[1].split("%")[0]) for line in said.splitlines() if "epoch" in line]
        self.assertLess(errors[-1], errors[0], said)

        open(self.path("stop"), "w").close()
        with self.assertRaisesRegex(SystemExit, "feed failed"):
            self.train("stopped.lzc")
        os.remove(self.path("stop"))
        with self.assertRaisesRegex(SystemExit, "another training"):
            self.train("stopped.lzc", "--wdl", "0.9")
        self.assertIn("goes on in epoch 2, portion 3", self.train("stopped.lzc"))
        self.assertEqual(self.read("stopped.lzc"), self.read("whole.lzc"))
        self.assertFalse(os.path.exists(self.path("stopped.lzc.state")))

    def test_the_network_says_who_played_its_games(self):
        self.train("n.lzc", "--epochs", "1")
        about = self.read("n.lzc.txt").decode()
        self.assertIn(self.t.fingerprint(self.path("n.lzc")), about)
        self.assertIn("1 00000000000000aa 5000", about)

    def test_a_random_network_depends_on_the_seed_only(self):
        for name, seed in (("a", "1"), ("b", "1"), ("c", "2")):
            self.assertIn("random network", self.run_it("--random", "--hidden", "8", "--seed", seed, "--out", self.path(name)))
        self.assertEqual(self.read("a"), self.read("b"))
        self.assertNotEqual(self.read("a"), self.read("c"))
        self.assertEqual(len(self.read("a")), 16 + 2 * (768 * 8 + 8 + 16 * 8) + 4 * 8)

    def test_without_games_there_is_no_training(self):
        with self.assertRaisesRegex(SystemExit, "no games"):
            self.run_it("--games", self.path("none*"), "--val", self.path("a.games"), "--out", self.path("x"))


if __name__ == "__main__":
    unittest.main()
