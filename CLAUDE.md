# dab

Rust. One binary with three front ends over one engine.

- `src/job.rs`: probing, engine choice, ffmpeg arguments, running and cancelling. All job logic goes here.
- `src/tui.rs` (ratatui), `src/gui.rs` and `src/theme.rs` (eframe), `src/main.rs` (one-shot CLI). Front ends only collect a `Spec`.

Check every change with:

    cargo fmt && cargo clippy --all-targets && cargo test

Rules:
- Never overwrite a file. Outputs come from `free_name`.
- Pass arguments as a list, never through a shell.
- Change the engine choice in `plan` only after timing both engines on the same input, and update the README table.

To look at the window without opening it: `DAB_SHOTS=/some/folder cargo test screenshots -- --ignored`.

The website is in `site/`. Re-record its videos after changing either app: `python3 scripts/record.py` (needs `pillow` and `pyte`).
