# Uji-Bridge

**Jobs, customers and quotes for the whole print shop.** Part of the print
shop suite with GinkgoCut, Katagami, SumiRIP, Hanabi and ShokujoDX. The
plan of the suite is `SUITE.md` and the milestones are `ROADMAP.md`, at the
root of the suite folder (two folders up).

> **Status:** 0.1.0, milestone U1 (customers, jobs and the job folder).
> Quotes (U2), files and art (U3), parts and sheets (U4) and PayPal
> invoices (U5) come next.

## First start

1. Install Uji-Bridge on each design computer
   (`Uji-Bridge-<version>-setup.exe`; no administrator rights needed).
2. On **one** computer: type the shared folder on the NAS (for example
   `\\nas\jobs`), give the shop name and the first job number, and click
   **Make a Job Server Here**.
3. On the other computers: type the same folder and click **Connect**.

The job server is a plain folder: `customers\C1001.json`,
`jobs\1001\job.json`, `jobs\1001\art\` and `jobs\1001\parts\`. Back it up
with the NAS backups.

## What it does (U1)

- **Customers:** add one with only a name; company, phone, email, address
  and notes. Search by any of them. Each customer shows their jobs.
- **Jobs:** the next job number is automatic. Customer, title, status
  (Quote, Approved, In production, Ready for pickup, Completed, Cancelled),
  due date, rush, notes. The job list shows late jobs first, then rush
  jobs, then by due date; filters: open, due this week, late, all.
- **Due dates as you type them:** `11/20`, `fri`, `tomorrow`, `+3`
  (days), `+2w` (weeks) or `2026-11-20`.
- **All computers see the same jobs:** a change on one computer shows on
  the others within about 2 seconds. If two computers change the same job,
  the second save stops with a message, so no change is lost without a
  warning.
- **Open Folder:** the folder of the job on the NAS, for its art and files.

Keys: Ctrl+N new job, Ctrl+Shift+N new customer, Ctrl+S save, Ctrl+F
search, F5 read the server again.

## Build

Needs Rust 1.95 or later (MSVC toolchain on Windows). The shared crate is
`..\..\Shared\shop-job`.

```bash
cargo run --release
```

Tests: `cargo test` here and in `..\..\Shared\shop-job`. Lints:
`cargo clippy --all-targets -- -D warnings`.

Windows installer (needs Inno Setup 6):

```bash
powershell -ExecutionPolicy Bypass -File tools/package-windows.ps1
```

## License

GPL-3.0-or-later, as the rest of the suite.
