#!/usr/bin/env python3
"""Checks before a commit and before a push. Switch them on once in each clone:

    git config core.hooksPath .githooks

    check-commit.py commit    what is about to be committed (.githooks/pre-commit)
    check-commit.py push      what is about to be pushed (.githooks/pre-push)
    check-commit.py tree      the quick checks on every file here (GitHub runs this)

A commit is tested as it will be stored, in a copy of its own, so files that are
changed but not part of the commit play no role. Only the parts it touches are
tested. `scripts/coverage.json` holds the share of tested lines: it may rise, and is
then updated in the same commit, but not fall.
"""
import ast
import collections
import concurrent.futures
import fcntl
import glob
import json
import os
import re
import shlex
import subprocess
import sys
import time
import tomllib

LARGE = 2_000_000  # bytes; nothing in the repository needs more
WORKERS = 5  # Rust tests at the same time
IMAGE = "localhost/labzero-dev:latest"
RECORD = "scripts/coverage.json"
SECRETS = {
    "a Lichess token": r"\blip_[A-Za-z0-9]{16,}",
    "a Telegram token": r"\b[0-9]{8,10}:[A-Za-z0-9_-]{35}\b",
    "a GitHub token": r"\b(?:gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,})",
    "an API key": r"\b(?:sk-[A-Za-z0-9_-]{20,}|AKIA[0-9A-Z]{16})\b",
    "a private key": r"-----BEGIN [A-Z ]*PRIVATE KEY",
}
PRIVATE_PATHS = r"(^|/)(\.env|priv/.*|id_[a-z0-9]+|.*\.(pem|key|asc|p12))$"


class Failed(Exception):
    pass


def run(cmd, cwd=None, env=None, **more):
    return subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True, **more)


def git(*args, env=None, cwd=None):
    r = run(["git", *args], cwd=cwd, env=env)
    if r.returncode:
        raise Failed(f"git {args[0]}: {r.stderr.strip()}")
    return r.stdout


def text_of(path):
    """The file as text, or None if it is not text."""
    try:
        with open(path, encoding="utf-8") as f:
            return f.read()
    except (UnicodeDecodeError, FileNotFoundError, IsADirectoryError):
        return None


# ---------------------------------------------------------------- quick checks


def find_secrets(text):
    return [(what, text.count("\n", 0, m.start()) + 1) for what, p in SECRETS.items() for m in re.finditer(p, text)]


def check_file(root, path):
    """Faults of a single file."""
    if re.search(PRIVATE_PATHS, path):
        return [f"{path}: private files do not belong in the repository"]
    full, faults = os.path.join(root, path), []
    if os.path.isfile(full) and os.path.getsize(full) > LARGE:
        faults.append(f"{path}: {os.path.getsize(full) / 1e6:.1f} MB, more than {LARGE / 1e6:.0f}")
    text = text_of(full)
    if text is None:
        return faults
    faults += [f"{path}:{line}: looks like {what}" for what, line in find_secrets(text)]
    for m in re.finditer(r"^(<{7}|>{7}) ", text, re.M):
        faults.append(f"{path}:{text.count(chr(10), 0, m.start()) + 1}: left over from a merge")
    try:
        if path.endswith(".json"):
            json.loads(text)
        elif path.endswith(".toml"):
            tomllib.loads(text)
    except ValueError as e:
        faults.append(f"{path}: {e}")
    if path.endswith(".sh") or re.match(r"#!.*\bbash\b", text):
        r = run(["bash", "-n", full])
        if r.returncode:
            faults.append(f"{path}: {r.stderr.strip().splitlines()[0]}")
    return faults


def broken_links(root, files):
    """Links in the documents to files that do not exist."""
    out = []
    for f in files:
        text = f.endswith(".md") and text_of(os.path.join(root, f))
        for m in re.finditer(r"\]\(([^)\s]+)\)", re.sub(r"```.*?```", "", text or "", flags=re.S)):
            target = m[1].split("#")[0]
            if target and not re.match(r"[a-z]+:", target):
                if not os.path.exists(os.path.join(root, os.path.dirname(f), target)):
                    out.append(f"{f}: no file {target}")
    return out


def block_end(text, start):
    """Position after the block whose opening brace is the first one from `start`."""
    depth = 0
    for m in re.compile(r"[{};]").finditer(text, start):
        if m[0] == ";" and depth == 0:
            return m.end()
        depth += {"{": 1, "}": -1}.get(m[0], 0)
        if m[0] == "}" and depth == 0:
            return m.end()
    return len(text)


def without_tests(path, text):
    """Rust code without comments and without what is compiled only for tests."""
    if path.endswith("tests.rs") or "/tests/" in path:
        return ""
    blank = lambda m: "" if m[0].startswith("//") else re.sub(r"[{};]", " ", m[0])
    text = re.sub(r'//[^\n]*|\br(#*)".*?"\1|"(?:[^"\\]|\\.)*"|\'(?:[^\'\\]|\\.)\'', blank, text, flags=re.S)
    while m := re.search(r"#\[cfg\(test\)\]", text):
        end = block_end(text, m.end())
        text = text[: m.start()] + "\n" * text.count("\n", m.start(), end) + text[end:]
    return text


def unused_rust(sources):
    """The compiler does not report public items of a library that nobody uses."""
    code = {f: without_tests(f, t) for f, t in sources.items()}
    words = collections.Counter(re.findall(r"\w+", "\n".join(code.values())))
    out = []
    for f, t in code.items():
        # Methods of a trait may be called by the language itself.
        traits = [(m.start(), block_end(t, m.start())) for m in re.finditer(r"\bimpl\b[^{};]*\bfor\b[^{};]*\{", t)]
        for m in re.finditer(r"(?<!')\b(fn|struct|enum|const|static|trait|type)\s+(\w+)", t):
            before = t[: m.start()].rstrip().rsplit("\n", 2)[-2:]
            if words[m[2]] > 1 or m[2] in ("main", "_") or any(a < m.start() < b for a, b in traits):
                continue
            if not any("no_mangle" in line or "export_name" in line for line in before):
                out.append(f"{f}:{t.count(chr(10), 0, m.start()) + 1}: {m[2]} is not used outside tests")
    return out


def unused_python(sources):
    is_test = lambda f: "/tests/" in f or os.path.basename(f).startswith("test_")
    words = collections.Counter(re.findall(r"\w+", "\n".join(t for f, t in sources.items() if not is_test(f))))
    called_by_others = r"test_|__|visit_|do_|forward$|main$"
    out = []
    for f, t in sources.items():
        try:
            tree = ast.parse(t)
        except SyntaxError as e:
            out.append(f"{f}:{e.lineno}: {e.msg}")
            continue
        own = collections.Counter(re.findall(r"\w+", t))
        for n in ast.walk(tree):
            if isinstance(n, (ast.Import, ast.ImportFrom)) and getattr(n, "module", "") != "__future__":
                names = [(a.asname or a.name).split(".")[0] for a in n.names]
                out += [f"{f}:{n.lineno}: import {name} is not used" for name in names if own[name] < 2 and name != "*"]
            elif isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)) and not is_test(f):
                if words[n.name] == 1 and not n.decorator_list and not re.match(called_by_others, n.name):
                    out.append(f"{f}:{n.lineno}: {n.name} is not used outside tests")
    return out


def unused_page(sources):
    """Functions and constants of the web page; packed files are left out."""
    kept = {f: t for f, t in sources.items() if max(map(len, t.split("\n"))) < 3000}
    words = collections.Counter(re.findall(r"[\w$]+", re.sub(r"(?m)^\s*//.*$", "", "\n".join(kept.values()))))
    return [
        f"{f}:{t.count(chr(10), 0, m.start()) + 1}: {m[1]} is not used"
        for f, t in kept.items()
        if f.endswith(("js", "mjs"))
        for m in re.finditer(r"\b(?:function|const|let|class)\s+([\w$]+)", t)
        if words[m[1]] == 1
    ]


def quick(root, files, changed):
    read = lambda *ends: {f: t for f in files if f.endswith(ends) and (t := text_of(os.path.join(root, f))) is not None}
    faults = [x for f in changed for x in check_file(root, f)]
    faults += broken_links(root, files)
    faults += unused_rust(read(".rs"))
    faults += unused_python(read(".py"))
    faults += unused_page({f: t for f, t in read(".js", ".mjs", ".html").items() if f.startswith(("site/", "tools/"))})
    return faults


# ------------------------------------------------------------ tests, coverage


class Coverage:
    """Tested and untested lines of one part."""

    def __init__(self):
        self.lines = {}  # file -> {line: tested}

    @classmethod
    def from_lcov(cls, text, root, only=""):
        c, name = cls(), None
        for line in text.splitlines():
            if line.startswith("SF:"):
                name = os.path.relpath(os.path.join(root, line[3:]), root)
            elif line.startswith("DA:") and name.startswith(only):
                n, hits = line[3:].split(",")[:2]
                seen = c.lines.setdefault(name, {})
                seen[int(n)] = seen.get(int(n), False) or int(hits) > 0
        return c

    @classmethod
    def from_python(cls, report):
        c = cls()
        for f, r in report["files"].items():
            if "/tests/" not in f and not os.path.basename(f).startswith("test_"):
                c.lines[f] = {n: True for n in r["executed_lines"]} | {n: False for n in r["missing_lines"]}
        return c

    def total(self):
        every = [tested for f in self.lines.values() for tested in f.values()]
        return {"lines": len(every), "tested": sum(every)}

    def untested(self, path, within=None):
        """Runs of untested lines, as (first, last)."""
        runs, open_ = [], False
        for n, tested in sorted(self.lines.get(path, {}).items()):
            if tested or (within is not None and n not in within):
                open_ = False
            elif open_:
                runs[-1][1] = n
            else:
                runs.append([n, n])
                open_ = True
        return [tuple(r) for r in runs]


def share(t):
    return 100 * t["tested"] / max(1, t["lines"])


def judge(old, new):
    """(is it good enough, is it to be recorded)

    Deleting code that was well tested lowers the share without making anything worse,
    so the number of untested lines has to grow as well before a commit is refused.
    A few lines more or less are chance, with several threads.
    """
    if old is None:
        return True, True
    more_untested = new["lines"] - new["tested"] > old["lines"] - old["tested"]
    if share(new) < share(old) - 0.1 and more_untested:
        return False, False
    return True, abs(share(new) - share(old)) >= 0.05 and (share(new) > share(old) or not more_untested)


def must(what, r, lines=40):
    if r.returncode:
        tail = "\n".join((r.stdout + r.stderr).strip().splitlines()[-lines:])
        raise Failed(f"{what} failed:\n{tail}")
    return r


def lint_rust(root, cache):
    must("cargo fmt", run(["cargo", "fmt", "--all", "--", "--check"], cwd=root))
    env = os.environ | {"CARGO_TARGET_DIR": f"{cache}/lint"}
    cmd = ["cargo", "clippy", "--locked", "--workspace", "--all-targets", "--", "-D", "warnings"]
    must("cargo clippy", run(cmd, cwd=root, env=env))


def test_rust(root, cache):
    """Every test in a process of its own: threads would slow each other down by counting."""
    env = os.environ | {
        "CARGO_TARGET_DIR": f"{cache}/target",
        "CARGO_PROFILE_RELEASE_LTO": "off",
        "CARGO_PROFILE_RELEASE_CODEGEN_UNITS": "16",
    }
    shown = must("cargo llvm-cov (install it with: cargo install cargo-llvm-cov)", run(["cargo", "llvm-cov", "show-env", "--sh"], cwd=root, env=env))
    for word in shlex.split(shown.stdout.replace("export ", "")):
        name, _, value = word.partition("=")
        env[name] = value
    must("cargo llvm-cov", run(["cargo", "llvm-cov", "clean", "--workspace"], cwd=root, env=env))
    built = run(["cargo", "test", "--locked", "--release", "--workspace", "--no-run", "--message-format=json-render-diagnostics"], cwd=root, env=env)
    must("the build of the tests", built)
    tests = []
    for line in built.stdout.splitlines():
        m = json.loads(line)
        if m.get("reason") == "compiler-artifact" and m["profile"]["test"] and m["executable"]:
            home = os.path.dirname(m["manifest_path"])
            listed = must("the list of tests", run([m["executable"], "--list", "--format", "terse"], cwd=home, env=env))
            tests += [(m["executable"], home, t[:-6]) for t in listed.stdout.splitlines() if t.endswith(": test")]
    one = lambda t: run([t[0], "--exact", t[2], "--test-threads=1"], cwd=t[1], env=env, timeout=300)
    with concurrent.futures.ThreadPoolExecutor(WORKERS) as pool:
        for (_, _, name), r in zip(tests, pool.map(one, tests)):
            must(f"the test {name}", r)
    out = f"{cache}/rust.lcov"
    must("cargo llvm-cov", run(["cargo", "llvm-cov", "report", "--release", "--lcov", "--output-path", out, "--ignore-filename-regex", "verifier/"], cwd=root, env=env))
    return len(tests), Coverage.from_lcov(text_of(out), os.path.realpath(root))


def test_python(root, cache):
    """In the container, as docs/guides/building_and_testing.md describes."""
    inner = (
        "python3 -m pytest -q -p no:cacheprovider --cov=lichess_bot --cov=scripts "
        "--cov-report=json:/tmp/c.json lichess_bot/tests scripts >&2; s=$?; cat /tmp/c.json; exit $s"
    )
    cmd = ["podman", "run", "--rm", "-v", f"{root}:/w:ro", "-w", "/w", "--cpus", "2", "-e", "PYTHONDONTWRITEBYTECODE=1"]
    r = run([*cmd, "-e", "COVERAGE_FILE=/tmp/.coverage", IMAGE, "sh", "-c", inner])
    if r.returncode == 125:
        raise Failed(f"podman does not run (podman machine start; ./scripts/podman/build-image):\n{r.stderr.strip()}")
    must("the Python tests", r)
    return int(re.search(r"(\d+) passed", r.stderr)[1]), Coverage.from_python(json.loads(r.stdout))


def test_page(root, cache):
    out = f"{cache}/page.lcov"
    tests = sorted(glob.glob("tools/*.test.mjs", root_dir=root))
    reports = ["--test-reporter=tap", "--test-reporter-destination=stdout", "--test-reporter=lcov", f"--test-reporter-destination={out}"]
    r = must("the page's tests", run(["node", "--test", "--experimental-test-coverage", *reports, *tests], cwd=root))
    return int(re.search(r"^# pass (\d+)", r.stdout, re.M)[1]), Coverage.from_lcov(text_of(out), root, "site/")


PARTS = {
    "rust": (r"^(engine|web|verifier/rust)/|^tools/(src|tests|Cargo)|^Cargo\.|^rust-toolchain", test_rust),
    "python": (r"\.py$|^lichess_bot/|^containers/", test_python),
    "page": (r"^site/.*\.js$|^tools/.*\.mjs$", test_page),
}


def added_lines(diff):
    """Line numbers a commit adds, from `git diff -U0`."""
    out, name = collections.defaultdict(set), None
    for line in diff.splitlines():
        if line.startswith("+++ "):
            name = line[6:]
        elif m := re.match(r"@@ -\S+ \+(\d+)(?:,(\d+))? @@", line):
            out[name] |= set(range(int(m[1]), int(m[1]) + int(m[2] or 1)))
    return out


def advice(cov, changed, new_lines):
    """What to test next: new lines first, then the longest untested piece."""
    spell = lambda f, r: f"{f}:{r[0]}" + (f"-{r[1]}" if r[1] > r[0] else "")
    new = [spell(f, r) for f in changed for r in cov.untested(f, new_lines[f])]
    old = sorted(((r[1] - r[0], f, r) for f in changed for r in cov.untested(f)), reverse=True)
    out = [f"    new lines without a test: {', '.join(new[:8])}" + (f" and {len(new) - 8} more" if len(new) > 8 else "")] if new else []
    return out + ([f"    worth a test next: {', '.join(spell(f, r) for _, f, r in old[:3])}"] if old else [])


def commit():
    started = time.time()
    top = git("rev-parse", "--show-toplevel").strip()
    os.chdir(top)
    cache = os.path.join(os.path.realpath(git("rev-parse", "--git-common-dir").strip()), "commit-check")
    root = f"{cache}/tree"
    os.makedirs(root, exist_ok=True)
    lock = open(f"{cache}/lock", "w")
    fcntl.flock(lock, fcntl.LOCK_EX)  # another worktree may be committing
    # A copy of the commit; only files that differ from the last one are written.
    tree = git("write-tree").strip()
    git(f"--work-tree={root}", "read-tree", "--reset", "-u", tree, env=os.environ | {"GIT_INDEX_FILE": f"{cache}/index"})
    files = git("ls-files", "-z").split("\0")[:-1]
    base = "HEAD" if run(["git", "rev-parse", "-q", "--verify", "HEAD"]).returncode == 0 else git("hash-object", "-t", "tree", "/dev/null").strip()
    changed = git("diff", "--cached", "--name-only", "--no-renames", "--diff-filter=d", "-z", base).split("\0")[:-1]
    touched = git("diff", "--cached", "--name-only", "--no-renames", "-z", base).split("\0")[:-1]
    new_lines = added_lines(git("diff", "--cached", "-U0", "--no-renames", "--no-color", "--no-ext-diff", base))

    if faults := quick(root, files, changed):
        raise Failed("\n".join(faults))
    print(f"  quick checks: {len(files)} files, {time.time() - started:.0f} s", flush=True)

    # The hook's own git variables must not reach the tests.
    for name in ("GIT_DIR", "GIT_WORK_TREE", "GIT_PREFIX", "GIT_OBJECT_DIRECTORY"):
        os.environ.pop(name, None)
    index = os.environ.pop("GIT_INDEX_FILE", "")
    record = json.loads(text_of(f"{root}/{RECORD}") or "{}")
    before = json.dumps(record)
    wanted = [p for p, (pattern, _) in PARTS.items() if any(re.search(pattern, f) for f in touched)]
    with concurrent.futures.ThreadPoolExecutor() as pool:
        lint = pool.submit(lint_rust, root, cache) if "rust" in wanted else None
        jobs = {p: pool.submit(PARTS[p][1], root, cache) for p in wanted}
        faults = []
        for part, job in jobs.items():
            try:
                count, cov = job.result()
            except (Failed, subprocess.TimeoutExpired) as e:
                faults.append(str(e))
                continue
            new, old = cov.total(), record.get(part)
            fine, keep = judge(old, new)
            was = f" (was {share(old):.1f}%)" if old else ""
            print(f"  {part}: {count} tests pass, {share(new):.1f}% of the lines are tested{was}")
            print("\n".join(advice(cov, changed, new_lines)), flush=True)
            if not fine:
                faults.append(f"{part}: fewer lines are tested than before, {share(old):.1f}% -> {share(new):.1f}%. Add a test.")
            if keep:
                record[part] = new
        if lint:
            try:
                lint.result()
            except Failed as e:
                faults.append(str(e))
    if faults:
        raise Failed("\n".join(faults))
    if json.dumps(record) != before:
        if os.path.basename(index).startswith("next-index"):
            print("  coverage changed; it is recorded with the next commit that names no files")
        else:
            with open(RECORD, "w") as f:
                f.write("{\n" + ",\n".join(f'  "{p}": {json.dumps(record[p])}' for p in sorted(record)) + "\n}\n")
            git("add", RECORD, env=os.environ | ({"GIT_INDEX_FILE": index} if index else {}))
            print(f"  coverage recorded in {RECORD}")
    print(f"  all checks passed in {time.time() - started:.0f} s")


# ----------------------------------------------------------------------- push


def push_faults(log, words):
    """Private words and secrets in the commits about to become public."""
    out = []
    for part in re.split(r"(?m)^commit (?=[0-9a-f]{40}$)", log)[1:]:
        sha, low = part[:10], part.lower()
        out += [f"{sha}: contains the private word '{w}'" for w in words if w in low]
        added = "\n".join(line for line in part.splitlines() if line.startswith(("+", " +")))
        out += [f"{sha}: adds what looks like {what}" for what, _ in find_secrets(added)]
    return out


def push(remote, lines):
    path = os.path.join(git("rev-parse", "--git-common-dir").strip(), "private-words")
    words = [w.strip().lower() for w in (text_of(path) or "").splitlines() if w.strip() and not w.startswith("#")]
    if not words:
        print(f"  no private words in {path}: only tokens and keys are looked for")
    faults = []
    for line in lines:
        ref, new, _, old = line.split()
        if set(new) == {"0"}:
            continue  # the branch is being deleted
        known = set(old) != {"0"} and run(["git", "cat-file", "-e", old]).returncode == 0
        commits = [f"{old}..{new}"] if known else [new, "--not", f"--remotes={remote}"]
        log = git("log", "--format=commit %H%n%an%n%B", "-p", "--cc", "--no-color", "--no-ext-diff", *commits, "--")
        faults += [f"{ref} {x}" for x in push_faults(log, words)]
    if faults:
        raise Failed("\n".join(dict.fromkeys(faults)))


def main():
    what = sys.argv[1] if len(sys.argv) > 1 else ""
    try:
        if what == "commit":
            commit()
        elif what == "push":
            push(sys.argv[2], sys.stdin.read().splitlines())
        elif what == "tree":
            files = [f for f in git("ls-files", "-z").split("\0")[:-1] if os.path.exists(f)]
            if faults := quick(".", files, files):
                raise Failed("\n".join(faults))
            print(f"{len(files)} files are fine")
        else:
            sys.exit(__doc__)
    except Failed as e:
        sys.exit(f"{what} refused:\n{e}")


if __name__ == "__main__":
    main()
