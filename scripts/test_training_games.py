import os
import sys

import pytest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from training_games import RECORD, Games, fingerprint

# Stands in for `feed`: 25 positions, each made of its own number, those of epoch 2
# backwards. In epoch 3 it fails after twelve and a half.
FEED = """#!{python}
import sys
if "bad.games" in sys.argv[-1]:
    sys.exit(1)
if sys.argv[1] == "count":
    print("0 00000000000000aa 20\\n1 00000000000000bb 5")
    sys.exit()
epoch, skip = int(sys.argv[3]), int(sys.argv[4])
numbers = list(range(25))[:: -1 if epoch == 2 else 1][skip:]
data = b"".join(bytes([n]) * 68 for n in numbers)
sys.stdout.buffer.write(data[: 850 if epoch == 3 else None])
sys.stdout.flush()
sys.exit(epoch == 3)
"""


@pytest.fixture
def games(tmp_path):
    feed = tmp_path / "feed"
    feed.write_text(FEED.format(python=sys.executable))
    feed.chmod(0o755)
    for name in ("a.games", "b.games"):
        (tmp_path / name).touch()
    return lambda *names: Games(str(feed), [str(tmp_path / n) for n in names], 2, 10)


def read(games, epoch, first=0):
    return [(k, list(part[::RECORD])) for k, part in games.portions(epoch, first)]


def test_games_are_counted_by_the_network_that_played_them(games):
    g = games("*.games")
    assert [os.path.basename(p) for p in g.paths] == ["a.games", "b.games"]
    assert g.sources == ["0 00000000000000aa 20", "1 00000000000000bb 5"]
    assert g.n == 25


def test_portions_go_on_where_they_stopped(games):
    g = games("a.games")
    whole = read(g, 1)
    assert whole == [(0, list(range(10))), (1, list(range(10, 20))), (2, list(range(20, 25)))]
    assert read(g, 1, 1) == whole[1:]
    assert read(g, 2)[0] == (0, list(range(24, 14, -1)))


def test_half_a_portion_is_not_taken_for_the_last_one(games):
    seen = []
    with pytest.raises(SystemExit, match="feed failed"):
        for k, _ in games("a.games").portions(3):
            seen.append(k)
    assert seen == [0]


def test_one_portion_can_be_enough(games):
    assert next(games("a.games").portions(1))[0] == 0


def test_missing_and_foreign_files_stop_it(games, tmp_path):
    with pytest.raises(SystemExit, match="no games"):
        games("none*")
    (tmp_path / "bad.games").touch()
    with pytest.raises(SystemExit, match="feed failed"):
        games("bad.games")


def test_fingerprint_is_the_one_datagen_writes(tmp_path):
    (tmp_path / "net").write_bytes(b"a")
    assert fingerprint(tmp_path / "net") == "af63dc4c8601ec8c"
