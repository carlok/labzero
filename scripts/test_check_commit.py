"""Tests of check-commit.py: each fault is made on purpose and has to be found."""
import importlib.util
import os
import subprocess
from pathlib import Path

import pytest

spec = importlib.util.spec_from_file_location("check_commit", Path(__file__).with_name("check-commit.py"))
cc = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cc)

# Put together here, so that this file does not look like a leak itself.
LICHESS = "lip_" + "a1B2c3D4e5F6g7H8i9J0"
TELEGRAM = "123456789" + ":" + "AbCdEfGhIjKlMnOpQrStUvWxYz012345678"
KEY = "-----BEGIN OPENSSH " + "PRIVATE KEY-----"


def write(root, files):
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    return list(files)


@pytest.mark.parametrize(
    "name, text, fault",
    [
        ("lichess_bot/.env", "x=1", "private files"),
        ("priv/recovery.pdf", "x", "private files"),
        ("deploy/server.pem", "x", "private files"),
        ("notes.md", f"token {LICHESS}\n", "notes.md:1: looks like a Lichess token"),
        ("bot.toml", f'a = 1\nb = "{TELEGRAM}"\n', "bot.toml:2: looks like a Telegram token"),
        ("key.txt", KEY, "looks like a private key"),
        ("a.rs", "fn a() {}\n<<<<<<< HEAD\n", "a.rs:2: left over from a merge"),
        ("a.json", '{"a": 1,}', "a.json:"),
        ("a.toml", "a = ", "a.toml:"),
        ("a.sh", "if true; then\n", "a.sh:"),
        ("hook", "#!/usr/bin/env bash\nif true; then\n", "hook:"),
        ("net.bin", "x" * (cc.LARGE + 1), "MB, more than"),
    ],
)
def test_faults_of_one_file(tmp_path, name, text, fault):
    write(tmp_path, {name: text})
    faults = cc.check_file(tmp_path, name)
    assert faults and fault in faults[0]


@pytest.mark.parametrize(
    "name, text",
    [
        ("lichess_bot/.env.example", "LICHESS_TOKEN=\n"),
        ("a.md", "Heading\n=======\n\nlip_short and 12:34\n"),
        ("a.sh", "#!/bin/bash\necho ok\n"),
        ("a.json", '{"a": 1}'),
    ],
)
def test_nothing_to_say_about_good_files(tmp_path, name, text):
    write(tmp_path, {name: text})
    assert cc.check_file(tmp_path, name) == []


def test_binary_files_are_not_read_as_text(tmp_path):
    (tmp_path / "a.png").write_bytes(b"\x89PNG\xff\xfe\x00")
    assert cc.check_file(tmp_path, "a.png") == []


def test_broken_links(tmp_path):
    text = "[a](b.md#part) [c](gone.md) [web](https://example.org) [here](#x)\n```\n[code](no.md)\n```\n"
    files = write(tmp_path, {"docs/a.md": text, "docs/b.md": ""})
    assert cc.broken_links(tmp_path, files) == ["docs/a.md: no file gone.md"]


def test_unused_rust():
    lib = """
pub fn used() -> &'static str { "{ //" }
pub fn alone() {} // alone, says a comment
#[cfg(test)]
pub fn helper() { let a = '}'; }
#[no_mangle]
pub extern "C" fn page_calls_me() {}
impl std::ops::Deref for Moves { fn deref(&self) { used(); } }
struct Moves;
#[cfg(test)]
mod tests {
    const J: &str = r#"{"a": "}"}"#;
    #[test]
    fn checks() { alone(); helper(); }
}
"""
    found = cc.unused_rust({"a/src/lib.rs": lib, "a/tests/x.rs": "fn all() { alone() }"})
    assert found == ["a/src/lib.rs:3: alone is not used outside tests"]


def test_unused_python():
    bot = """
from __future__ import annotations
import os
import sys

def used():
    return os.name

def alone():
    return used()

@fixture
def wanted_by_name():
    pass
"""
    found = cc.unused_python({"bot.py": bot, "tests/test_bot.py": "import bot\nbot.alone()\n", "bad.py": "def ("})
    assert found[:2] == ["bot.py:4: import sys is not used", "bot.py:9: alone is not used outside tests"]
    assert len(found) == 3 and found[2].startswith("bad.py:1:")


def test_unused_page():
    files = {
        "site/a.js": "export function start() {}\nconst lost = 1; // lost\n",
        "site/index.html": "<script>start()</script>",
        "site/packed.js": "const x=1;" * 400,
    }
    # The comment at the end of a line counts as a use; one on its own line does not.
    assert cc.unused_page(files) == []
    files["site/a.js"] = "// lost\nexport function start() {}\nconst lost = 1;\n"
    assert cc.unused_page(files) == ["site/a.js:3: lost is not used"]


def cover(tested, lines):
    return {"tested": tested, "lines": lines}


@pytest.mark.parametrize(
    "old, new, fine, keep",
    [
        (None, cover(5, 10), True, True),
        (cover(880, 1000), cover(980, 1100), True, True),  # more lines, better tested
        (cover(880, 1000), cover(900, 1100), False, False),  # 80 new lines without a test
        (cover(880, 1000), cover(780, 900), True, True),  # tested code deleted: nothing got worse
        (cover(8800, 10000), cover(8799, 10000), True, False),  # chance
        (cover(8800, 10000), cover(8801, 10000), True, False),
        (cover(880, 1000), cover(880, 1000), True, False),
    ],
)
def test_coverage_may_rise_but_not_fall(old, new, fine, keep):
    assert cc.judge(old, new) == (fine, keep)


def test_coverage_reports_are_read_and_give_advice():
    lcov = "SF:/r/site/a.js\nDA:1,1\nDA:2,0\nDA:3,0\nDA:5,0\nend_of_record\nSF:/r/tools/x.mjs\nDA:1,0\n"
    cov = cc.Coverage.from_lcov(lcov, "/r", "site/")
    assert cov.total() == cover(1, 4)
    assert cov.untested("site/a.js") == [(2, 5)]
    lines = cc.advice(cov, ["site/a.js"], {"site/a.js": {3}})
    assert "new lines without a test: site/a.js:3" in lines[0]
    assert "worth a test next: site/a.js:2-5" in lines[1]

    report = {"files": {"bot.py": {"executed_lines": [1, 2], "missing_lines": [4]}, "x/tests/a.py": {}}}
    assert cc.Coverage.from_python(report).total() == cover(2, 3)


def test_added_lines():
    diff = "+++ b/a.rs\n@@ -1,0 +2,3 @@\n+x\n@@ -9 +12 @@\n+y\n+++ b/b.rs\n@@ -4,2 +3,0 @@\n"
    assert cc.added_lines(diff) == {"a.rs": {2, 3, 4, 12}, "b.rs": set()}


@pytest.fixture
def repo(tmp_path, monkeypatch):
    """A repository with one commit on its server, and a hook to call."""
    for name in [n for n in os.environ if n.startswith("GIT_")]:
        monkeypatch.delenv(name)
    for who in ("AUTHOR", "COMMITTER"):
        monkeypatch.setenv(f"GIT_{who}_NAME", "Test")
        monkeypatch.setenv(f"GIT_{who}_EMAIL", "test@example.org")
    server, here = tmp_path / "server.git", tmp_path / "here"
    subprocess.run(["git", "init", "-q", "--bare", server], check=True)
    subprocess.run(["git", "init", "-q", "-b", "main", here], check=True)
    monkeypatch.chdir(here)
    commit(here, "a.md", "one\n", "first")
    cc.git("remote", "add", "origin", str(server))
    cc.git("push", "-q", "origin", "main")
    return here


def commit(repo, name, text, message):
    write(repo, {name: text})
    cc.git("add", "-A")
    cc.git("commit", "-q", "-m", message)
    return cc.git("rev-parse", "HEAD").strip()


def try_push(old, new):
    cc.push("origin", [f"refs/heads/main {new} refs/heads/main {old}"])


def test_push_stops_private_words_and_tokens(repo):
    (repo / ".git/private-words").write_text("# comment\nSecretName\n")
    first = cc.git("rev-parse", "HEAD").strip()
    good = commit(repo, "a.md", "two\n", "second")
    try_push(first, good)
    for name, text, message in [
        ("a.md", "about secretname\n", "third"),
        ("a.md", "three\n", "Prepare SECRETNAME"),
        ("secretname.md", "four\n", "fourth"),
    ]:
        bad = commit(repo, name, text, message)
        with pytest.raises(cc.Failed, match="private word 'secretname'"):
            try_push(good, bad)
        # A new branch is compared with everything the server has.
        with pytest.raises(cc.Failed, match="private word"):
            try_push("0" * 40, bad)
        cc.git("reset", "-q", "--hard", good)
    leak = commit(repo, "b.md", f"{LICHESS}\n", "fifth")
    cleaned = commit(repo, "b.md", "nothing\n", "sixth")
    assert leak != cleaned
    with pytest.raises(cc.Failed, match="Lichess token"):
        try_push(good, cleaned)  # still in the history
    try_push(leak, "0" * 40)  # deleting a branch shows nothing


def test_a_commit_is_checked_as_it_will_be_stored(repo, capsys):
    # The file here is good again, but the bad version is what would be committed.
    write(repo, {"b.md": "[x](gone.md)\n"})
    cc.git("add", "-A")
    write(repo, {"b.md": "fine\n"})
    with pytest.raises(cc.Failed, match="b.md: no file gone.md"):
        cc.commit()
    cc.git("add", "-A")
    cc.commit()
    assert "all checks passed" in capsys.readouterr().out


def test_coverage_is_recorded_in_the_commit_and_may_not_fall(repo, monkeypatch, capsys):
    cov = cc.Coverage()
    monkeypatch.setitem(cc.PARTS, "python", (r"\.py$", lambda root, cache: (3, cov)))
    write(repo, {"scripts/a.py": "import os\nprint(os.name)\n"})
    cc.git("add", "-A")
    cov.lines = {"scripts/a.py": {1: True, 2: False}}
    cc.commit()
    assert '"tested": 1' in cc.git("show", ":scripts/coverage.json")
    assert "new lines without a test: scripts/a.py:2" in capsys.readouterr().out
    cc.git("commit", "-qm", "with coverage")

    write(repo, {"scripts/a.py": "import os\nprint(os.name)\nprint(os.name)\n"})
    cc.git("add", "-A")
    cov.lines = {"scripts/a.py": {1: True, 2: False, 3: False}}
    with pytest.raises(cc.Failed, match="fewer lines are tested than before, 50.0% -> 33.3%"):
        cc.commit()

    def red(root, cache):
        raise cc.Failed("the Python tests failed")

    monkeypatch.setitem(cc.PARTS, "python", (r"\.py$", red))
    with pytest.raises(cc.Failed, match="the Python tests failed"):
        cc.commit()


def test_every_part_is_found_by_its_files():
    parts = lambda f: [p for p, (pattern, _) in cc.PARTS.items() if cc.re.search(pattern, f)]
    assert parts("engine/src/uci.rs") == parts("tools/tests/data.rs") == parts("Cargo.lock") == ["rust"]
    assert parts("lichess_bot/config.example.toml") == parts("scripts/check-build.py") == ["python"]
    assert parts("site/rating.js") == parts("tools/ratings.test.mjs") == ["page"]
    assert parts("README.md") == parts("docs/why.md") == []
