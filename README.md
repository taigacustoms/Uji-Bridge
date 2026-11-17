# Uji-Bridge

**Jobs, customers and quotes for the whole print shop.** Part of the print
shop suite with GinkgoCut, Katagami, SumiRIP, Hanabi and ShokujoDX. The
plan of the suite is `SUITE.md` and the milestones are `ROADMAP.md`, at the
root of the suite folder (two folders up).

> **Status:** 0.3.0: milestones U1 (customers, jobs and the job folder),
> U2 (quotes) and U3 (files and notes). Parts and sheets (U4) and PayPal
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

## Quotes (U2)

- **Shop Settings** (top right; on the job server, so all computers share
  them): shop name, address, phone, email, website and the **logo** (PNG);
  labor rate, markup on materials, minimum order, rush %, deposit %, how
  long a quote is valid, **sales tax** (9.25% for Salina, KS 67401: check
  the shop address with the Kansas Department of Revenue rate lookup) and
  the terms; a **price list** of things you sell often; the **email**
  account.
- **A job's Quotes page:** lines with a work type, a description, quantity,
  unit price, materials (the markup is added), labor hours (at the labor
  rate) and tax on or off. Rush and tax exempt (customers can be marked tax
  exempt with their certificate number). The totals show the minimum
  charge, rush, tax, total and the deposit.
- **Versions:** a sent quote is locked; **New Version** makes v2 from it.
  Each quote keeps the rates it was made with.
- **Open PDF:** the PDF for the customer (logo, lines with their prices
  only, totals, deposit, message and terms), saved in the job folder as
  `quotes\Q1042-v1.pdf`.
- **Send…:** emails the PDF from the shop's address and marks the quote
  Sent. **Mark Sent** if you gave it another way. **Accepted** makes a job
  in Quote status Approved; **Declined** records the answer.

## Files and notes (U3)

- **Files page of a job:** drag files from Explorer onto the window (or
  **Add Files…**): art, references, photos, emails saved as `.eml`, whole
  folders. They are copied to the job folder on the NAS (`jobs\<n>\art\`),
  so every computer sees them. A name that is there already gets a number
  (`logo (2).png`). Pictures show a thumbnail. **Open** (or double-click)
  opens a file with its usual program. **Remove** moves the file to the
  `removed` folder of the job; it is not deleted.
- **Notes page of a job:** a log of dated notes (a call, a change, what the
  customer said), each with the computer that wrote it. Two computers can
  add notes at the same time. Ctrl+Enter adds the note.
- The notes field of the Details page is now **Instructions**: the
  description of the work, which you can change at any time.

### Email setup (once on each computer)

1. In the Google account that sends quotes (for example `invoicing@` the
   shop domain), turn on 2-Step Verification.
2. Make an app password at <https://myaccount.google.com/apppasswords>.
3. In Uji-Bridge: Shop Settings > Email. Type the address, paste the app
   password, click **Save Password**, then **Send Test**.

The password is saved in Windows Credential Manager on that computer only,
never on the NAS.

Keys: Ctrl+N new job, Ctrl+Shift+N new customer, Ctrl+S save (the job, the
customer or the quote), Ctrl+F search, F5 read the server again.

Start options: `--server <folder>`, `--job <number>` with `--quotes`,
`--files` or `--notes`, and `--shop-settings` (open a job, one of its pages
or Shop Settings at the start).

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
