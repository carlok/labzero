# Running the Lichess bot on a Linux VM

Needs a Lichess account that is already a BOT account, outbound HTTPS, Python
3.11+, and Rust to build the engine. No inbound port has to be opened.

Run as root on the VM:

```bash
useradd --system --create-home --shell /bin/bash labzero
git clone https://github.com/carlok/labzero /opt/labzero
chown -R labzero:labzero /opt/labzero
```

As the `labzero` user, in `/opt/labzero`:

```bash
RUSTFLAGS="-C target-cpu=native" cargo build --release -p labzero
mkdir -p lichess_bot/bin && cp target/release/labzero lichess_bot/bin/labzero
cp lichess_bot/config.example.toml lichess_bot/config.toml
cp lichess_bot/.env.example lichess_bot/.env && chmod 600 lichess_bot/.env
```

Then edit:

- `lichess_bot/.env`: the token (`bot:play`, `challenge:read`, `challenge:write`).
- `lichess_bot/config.toml`: `engine = "lichess_bot/bin/labzero"`, and `threads`
  no higher than the VM's number of cores.

Try one game by hand before installing the service. The first run also creates
the Python environment:

```bash
lichess_bot/run-local.sh --challenge-loop --unrated --games 1
```

Install the service as root:

```bash
cp deploy/lichess/labzero-lichess.service /etc/systemd/system/
systemctl daemon-reload
systemctl enable --now labzero-lichess
journalctl -u labzero-lichess -f
```

Notes:

- Run the account in one place only. Two copies with the same token answer the
  same challenges and play the same games.
- `systemctl stop` abandons a running game. Pause through the challenge control
  file first (`lichess_bot/README.md`) and stop when the game is over.
- Change `--unrated` to `--rated` in the unit when casual games look right.
- To update: `git pull`, rebuild, copy the binary, restart the service.
