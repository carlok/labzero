# Running the Lichess bot on a Linux VM

The account, the token and the settings are explained in the
[setup guide](../../docs/guides/bot_setup.md) and the
[settings](../../docs/guides/bot_settings.md).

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

Optional, for speed: set aside large memory pages for the hash table, one 2 MB
page for every 2 MB of `hash_mb` in `config.toml` (128 pages for 256 MB). On a 2-core VM this
made the engine 11% faster. As root:

```bash
echo 'vm.nr_hugepages = 128' > /etc/sysctl.d/60-labzero-hugepages.conf
sysctl vm.drop_caches=3 vm.compact_memory=1 vm.nr_hugepages=128
grep HugePages_Total /proc/meminfo
```

The last line should say 128. If it says less, memory is too scattered: repeat the
second command, or reboot. The engine uses these pages if there are enough for the
whole table and ordinary memory otherwise. Nothing else can use them, so set aside
only what the engine needs.

Notes:

- Run the account in one place only. Two copies with the same token answer the
  same challenges and play the same games.
- `systemctl stop` abandons a running game. Pause through the challenge control
  file first ([how](../../docs/guides/bot_operation.md#stopping-after-the-current-game)) and stop when the game is over.
- Change `--unrated` to `--rated` in the unit when casual games look right.
- To update: `git pull`, rebuild, copy the binary, restart the service.
