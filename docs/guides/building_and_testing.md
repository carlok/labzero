# Building and testing

There are two builds. The native one is for playing and for measuring strength. The
one in a Podman container is for checks that give the same result on every computer.

## Native build

Installs Rust with rustup if needed:

```bash
./scripts/build-host-engine.sh
```

The program is `target/release/labzero`. For the fastest build, which runs only on
computers like yours:

```bash
RUSTFLAGS="-C target-cpu=native" cargo build --release -p labzero
```

Tests and style checks of the engine and the tools:

```bash
cargo test --release --workspace
cargo clippy --release --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

## Checks before each commit

Switch them on once in each clone:

```bash
git config core.hooksPath .githooks
```

[scripts/check-commit.py](../../scripts/check-commit.py) then looks at every commit as
it will be stored, and refuses it if

- a test fails, or `cargo fmt` or `cargo clippy` complains;
- a smaller share of the lines is tested than before. The shares are in
  [scripts/coverage.json](../../scripts/coverage.json), which rises with the commit;
- a function, constant or import is used nowhere, or only by tests;
- a file contains something like a token or a private key, is larger than 2 MB, or does
  not parse (JSON, TOML, shell);
- a document links to a file that does not exist.

It also names the new lines that no test reaches. Only the parts a commit touches are
tested: Rust, Python (in the container below) or the page. On an M-series Mac this takes
about 35 seconds for the engine, 10 for the bot and one for documents. It needs
`cargo install cargo-llvm-cov`, and Node.js for the page.

Before a push, the same program searches the commits for tokens and for the words listed
in `.git/private-words`, one per line. That file stays on your computer.

## In the container

Needs [Podman](https://podman.io/). On macOS, start its virtual machine first
(`podman machine init && podman machine start`).

| Command | Purpose |
|---------|---------|
| `./scripts/podman/build-image` | build the image, once |
| `./scripts/podman/ci` | the checks that also run on GitHub: style, all tests, move counts, a few games |
| `./scripts/podman/run python3 -m pytest -q --no-cov lichess_bot/tests scripts` | tests of the Lichess bot and the scripts |
| `./scripts/podman/verify-deep` | move counts to depth 6, 200 random games, comparison with two Rust libraries |
| `./scripts/podman/gauntlet --smoke` | short tournament |
| `./scripts/podman/gauntlet` | long tournament |
| `./scripts/podman/bot --dry-run` | the Lichess bot without Lichess |
| `./scripts/podman/shell` | a shell in the container |

The image is `labzero-dev`, defined in
[containers/Containerfile.dev](../../containers/Containerfile.dev): Rust stable, Python
with the packages in `verifier/python/requirements.txt`, Stockfish from Debian (only as
an opponent and judge) and Fastchess. The engine built there is
`.cargo-target/release/labzero`. It is a Linux program and does not run on macOS.
`ci` and `release` keep a log in `data/lab_log.md`, which Git ignores.

## Measuring strength

A change is judged by a match between the old and the new engine:

```bash
cargo run --release -p labzero-tools --bin matchrun -- --a NEW --b OLD \
  --openings tools/real_openings.epd --games 1000 --conc 8 --bank 1500 --inc 15
```

`tools/real_openings.epd` holds 20,000 level positions from real play, each with
different pawns. The 1,178 random ones in `tools/release_openings.epd` stay as a second
test: they flatter new networks, probably because those learned from games with such
openings.

`--movestogo 40` gives both sides the `--bank` again after every 40 moves, as in the
40-move controls of the rating lists. Two threads, for example, are
`--a-opt Threads=2 --b-opt Threads=2`, with half the `--conc`.

`labzero bench` searches 24 positions and prints the nodes and the speed. The node
count must be the same in every build of the same source.

New versions go through the [release checks](../results/release_checks.md). How the
published figures are measured is explained under [strength](../strength.md).

`./scripts/host-gauntlet.sh` and `./scripts/host-benchmark.sh` are the older scripts
for matches against a weakened Stockfish; see
[docs/strength/README.md](../strength/README.md).

## Publishing a version

1. Run the release checks and record them.
2. Set the version in `engine/Cargo.toml` and add it to `CHANGELOG.md`.
3. Push a tag such as `v0.9.1`. GitHub then builds the programs for Windows, macOS and
   Linux, checks them and publishes them
   ([release.yml](../../.github/workflows/release.yml)). To build and check without
   publishing: `gh workflow run release.yml`. The version is part of every file name, as
   in `labzero-0.9.1-windows-x86_64-avx2.exe`.
4. Change the five download links in `site/index.html` to the new version. Until then the
   page offers the previous one.
5. When the bot starts to play with the new version, add its first game to `VERSIONS` in
   `site/rating.js`, for the mark in the rating chart.

The check, `scripts/check-build.py ENGINE`, tests the rules and searches 25 positions.
All builds of one version have to give the same moves and node counts. For Windows and
Linux there are two files: the one with `avx2` in its name is 30 to 50% faster and runs
on most computers sold since about 2014, the other one on every 64-bit PC.
