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

## In the container

Needs [Podman](https://podman.io/). On macOS, start its virtual machine first
(`podman machine init && podman machine start`).

| Command | Purpose |
|---------|---------|
| `./scripts/podman/build-image` | build the image, once |
| `./scripts/podman/ci` | the checks that also run on GitHub: style, engine tests, move counts, a few games |
| `./scripts/podman/run python3 -m pytest -q --no-cov lichess_bot/tests` | tests of the Lichess bot |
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
3. Push a tag such as `v0.8.0`. GitHub then builds the programs for Windows, macOS and
   Linux, checks them and publishes them
   ([release.yml](../../.github/workflows/release.yml)). To build and check without
   publishing: `gh workflow run release.yml`. The version is part of every file name, as
   in `labzero-0.8.0-windows-x86_64-avx2.exe`.
4. Change the five download links in `site/index.html` to the new version. Until then the
   page offers the previous one.
5. When the bot starts to play with the new version, add its first game to `VERSIONS` in
   `site/rating.js`, for the mark in the rating chart.

The check, `scripts/check-build.py ENGINE`, tests the rules and searches 25 positions.
All builds of one version have to give the same moves and node counts. For Windows and
Linux there are two files: the one with `avx2` in its name is 30 to 50% faster and runs
on most computers sold since about 2014, the other one on every 64-bit PC.
