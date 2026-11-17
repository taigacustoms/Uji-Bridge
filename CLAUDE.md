# CLAUDE.md

Uji-Bridge is the job program of the print shop suite: customers, jobs,
quotes, files, parts and sheets. Read `../../SUITE.md` (the architecture)
and `../../ROADMAP.md` (section 1: milestones U1 to U5 and their exit tests)
before a task. If a task conflicts with them, stop and ask the owner.

## Rules

1. Records, the job folder, the barcode text and the part status are in the
   shared crate `../../Shared/shop-job` (no UI). Each program of the suite
   uses it, so a change there must keep the files that older versions wrote
   readable (`#[serde(default)]` on every record). Change its tests with it.
2. The job server is a shared folder (an SMB share on the NAS). Write
   records only through `JobServer` (temporary file, then rename; the
   revision check). Never write a file of the server by another way.
3. The window never waits for the network in a loop: reading is in
   `sync.rs` (its own thread). Saves are small single files.
4. A save from an old copy is a conflict, not an overwrite: show it and
   offer Load Again.
5. Tests never read or write the real settings (`cfg!(test)` in
   `settings.rs`) or the real job server (they use temporary folders).
6. Before each commit: `cargo fmt`, `cargo clippy --all-targets -- -D
   warnings` and `cargo test`, here and in `../../Shared/shop-job`.
7. Commit or push only when the owner asks. Commits use the TAIGA identity
   with the GitHub no-reply address.

## Notes

- egui 0.36 (`eframe::App::ui`, `egui::Panel::left/top/bottom`,
  `egui::Modal`). Check the source in the cargo registry before you use an
  API from memory.
- The color of Uji-Bridge is the red of the Uji bridge, `theme::ACCENT`
  (226, 52, 58). The icon is `icon/Uji-Bridge.*`, made by
  `../../tools/make_suite_icons.py`.
- Command names and buttons are in title case; tooltips and messages are
  sentences. Write docs and comments in short, simple sentences.
- Version: `version` in `Cargo.toml`. Installer: `tools/package-windows.ps1`
  makes `dist/Uji-Bridge-<version>-setup.exe`.
