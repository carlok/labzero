import importlib.util
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location("compare_on_games", ROOT / "scripts" / "compare-on-games.py")
compare = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = compare
spec.loader.exec_module(compare)


def game(**changes):
    # 3+2: White's first two moves gain the increment (book), the third takes five seconds
    base = {
        "id": "abcd1234",
        "players": {"white": {"user": {"name": "LabZeroBot0"}}, "black": {"user": {"name": "Other"}}},
        "moves": "e4 e5 Nf3 Nc6 Bb5 a6 Ba4 Nf6",
        "clock": {"initial": 180, "increment": 2},
        "clocks": [18000, 18000, 18200, 17500, 17900, 17000, 17600, 16500],
        "winner": "black",
    }
    return base | changes


def row(**changes):
    base = {
        "game": "g1", "ply": 40, "white": True, "result": 0.0, "played": "e2e4", "old": "e2e4", "new": "d2d4",
        "fen": "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1", "value": {"e2e4": 0.30, "d2d4": 0.50},
    }
    return base | changes


def test_result_is_seen_from_the_users_side():
    assert compare.side_and_result(game(), "labzerobot0") == (True, 0.0)
    assert compare.side_and_result(game(), "Other") == (False, 1.0)
    drawn = game()
    del drawn["winner"]
    assert compare.side_and_result(drawn, "LabZeroBot0") == (True, 0.5)


def test_book_moves_are_left_out():
    found = compare.decisions(game(), "LabZeroBot0")
    assert [(d["ply"], d["played"]) for d in found] == [(4, "f1b5"), (6, "b5a4")]
    assert found[0]["board"].move_stack and found[0]["board"].fullmove_number == 3


def test_black_side_thinks_from_its_first_slow_move():
    assert [d["ply"] for d in compare.decisions(game(), "Other")] == [3, 5, 7]


def test_forced_moves_are_left_out():
    # after 3.Qxf7+ the only legal move is 3...Kxf7
    forced = game(moves="e4 e5 Qh5 Nf6 Qxf7+ Kxf7 Nf3 h6")
    assert [d["ply"] for d in compare.decisions(forced, "Other")] == [3, 7]


def test_loss_is_measured_from_the_best_move_seen():
    assert abs(compare.loss(row(), "old") - 0.20) < 1e-9
    assert compare.loss(row(), "new") == 0


def test_report_counts_serious_mistakes_and_gain():
    rows = [row(), row(game="g2", result=1.0, white=False, old="d2d4", new="d2d4", played="d2d4")]
    text = compare.report(rows)
    assert "2 positions from 2 games. Same move in 50%; new clearly better in 1, old in 0." in text
    assert "old 10.00, new 0.00, played 10.00" in text
    assert "| All positions | 2 | 10.00 | 0.00 | 1 | 0 |" in text
    assert "| With Black | 1 | 0.00 | 0.00 | 0 | 0 |" in text


def test_turning_points_list_only_lost_games_at_their_costliest_move():
    small = row(ply=10, value={"e2e4": 0.49, "d2d4": 0.50})
    won = row(game="g2", result=1.0)
    no_mistake = row(game="g3", value={"e2e4": 0.48, "d2d4": 0.50})
    lines = compare.turning_points([small, row(), won, no_mistake]).splitlines()
    assert len(lines) == 3
    assert "https://lichess.org/g1#40" in lines[2] and "| 21 | e4 −20 | e4 −20 | d4 −0 |" in lines[2]
