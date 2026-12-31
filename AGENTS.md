# LabZero Agent Notes

Use these repo-local notes in addition to the user's global agent guidance.

- Prefer `rtk` for shell commands when it is available.
- Inspect the current dirty worktree before editing. Do not revert user or other-agent artifacts.
- Keep strength claims tied to artifacts. Stockfish limited-Elo rows are project-relative only.
- Run `git config core.hooksPath .githooks` once in each clone. Every commit has green tests and at least the tested lines of the one before, and new code comes with a test. Never use `--no-verify` or lower `scripts/coverage.json` by hand.
- Every new engine version goes through both checks in `docs/results/release_checks.md`, and the results are recorded there, good or bad.
- `docs/README.md` lists the current documents. `docs/archive/` is history: do not update it or take settings from it.
- The default release build uses the workspace `[profile.release]` in `Cargo.toml`: thin LTO, one codegen unit, and panic abort. Do not move this profile into `engine/Cargo.toml`; Cargo ignores package-local profiles in this workspace.
- Use `scripts/host-nps-bench.sh` before changing release/profile/performance settings. Treat NPS results as speed evidence, not strength evidence.
- Do not use more threads than the computer has cores.
- Lichess notifications are optional and best-effort. Keep secrets in `lichess_bot/.env`, not tracked config.
