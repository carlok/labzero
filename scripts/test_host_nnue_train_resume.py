from __future__ import annotations

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

try:
    import chess  # noqa: F401
    import torch
except ImportError as exc:  # pragma: no cover - environment dependent
    chess = None  # type: ignore[assignment]
    torch = None  # type: ignore[assignment]
    MISSING_DEP = exc
else:
    MISSING_DEP = None


def _run_trainer(
    tmp_path: Path, data: Path, ckpt: Path, out: Path
) -> subprocess.CompletedProcess[str]:
    script = Path(__file__).with_name("host-nnue-train.py")
    result = subprocess.run(
        [
            sys.executable,
            str(script),
            "--data",
            str(data),
            "--hidden",
            "4",
            "--epochs",
            "1",
            "--batch",
            "2",
            "--lr",
            "1e-3",
            "--lambda-result",
            "0.0",
            "--out",
            str(out),
            "--ckpt",
            str(ckpt),
            "--device",
            "cpu",
        ],
        cwd=tmp_path,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        raise AssertionError(
            f"trainer failed with code {result.returncode}\n"
            f"stdout:\n{result.stdout}\n"
            f"stderr:\n{result.stderr}"
        )
    return result


def _checkpoint_epoch(path: Path) -> int:
    return int(torch.load(path, map_location="cpu")["epoch"])


class HostNnueTrainResumeTest(unittest.TestCase):
    @unittest.skipIf(MISSING_DEP is not None, f"trainer dependency missing: {MISSING_DEP}")
    def test_resume_trains_requested_additional_epochs(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            data = tmp_path / "tiny.txt"
            ckpt = tmp_path / "train.ckpt"
            first_out = tmp_path / "first.nnue"
            second_out = tmp_path / "second.nnue"
            data.write_text(
                "\n".join(
                    [
                        "rn1qkbnr/pppbpppp/8/3p4/3P4/2N2N2/PPP1PPPP/R1BQKB1R w KQkq - 2 4;0.5;12",
                        "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 2;0.5;-8",
                        "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/8/PPPP1PPP/RNBQK1NR b KQkq - 2 3;0.5;35",
                        "rnbqkb1r/pppppppp/5n2/8/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 1 2;0.5;-20",
                    ]
                )
                + "\n",
                encoding="utf-8",
            )

            first = _run_trainer(tmp_path, data, ckpt, first_out)

            self.assertTrue(first_out.is_file())
            self.assertEqual(_checkpoint_epoch(ckpt), 1)
            self.assertIn("epoch 1/1 loss=", first.stdout)

            second = _run_trainer(tmp_path, data, ckpt, second_out)

            self.assertTrue(second_out.is_file())
            self.assertEqual(_checkpoint_epoch(ckpt), 2)
            self.assertIn(f"resumed from {ckpt} at epoch 1", second.stdout)
            self.assertIn("epoch 2/2 loss=", second.stdout)


if __name__ == "__main__":
    unittest.main()
