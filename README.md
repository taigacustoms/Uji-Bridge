# Uji-Bridge

**Jobs, customers, quotes and parts for the whole print shop.** Part of the print
shop suite with GinkgoCut, Katagami, SumiRIP, Hanabi and ShokujoDX. The
plan of the suite is `SUITE.md` and the milestones are `ROADMAP.md`, at the
root of the suite folder (two folders up).

> **Status:** 0.7.0: milestones U1 (customers, jobs and the job folder),
> U2 (quotes), U3 (files and notes), U4 (parts and sheets) and U5
> (invoices and PayPal), with mockups, more windows, file previews, repeat
> items and the requests of the floor programs. PayPal is tested against a fake
> PayPal on the computer; try the Sandbox before Live.

## First start

1. Install Uji-Bridge on each design computer
   (`Uji-Bridge-<version>-setup.exe`; no administrator rights needed).
2. On **one** computer: type the shared folder on the NAS (for example
   `\\nas\jobs`), give the shop name and the first job number, and click
   **Make a Job Server Here**.
3. On the other computers: type the same folder and click **Connect**.

The job server is a plain folder: `customers\C1001.json`,
`jobs\1001\job.json`, `jobs\1001\art\`, `jobs\1001\parts\`,
`jobs\1001\sheets\`, `jobs\1001\mockups\`, `invoices\1001-1.json` and `repeat\C1001\`. Back it up with the NAS backups.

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

## Parts and sheets (U4)

- **Parts page of a job:** **Add Part** for each machine (vinyl, DTF,
  embroidery, screen print, laser). Each part has the work, the machine,
  the quantity, the material, what to make, notes for the operator and its
  art (tick the files of the job). Its barcode is `<job>-<part>`, for
  example `1042-01`.
- **Send to GinkgoCut** (or the program of the part): saves the job, makes
  the part folder `jobs\<n>\parts\01-vinyl\` with `part.json` (the job
  details for the program) and a copy of the art, and opens the program.
  GinkgoCut opens the whole part (its saved design, or all its art with the
  job details); the other programs open with the art. If the program is
  not installed on this computer, the folder opens.
- **Status:** Waiting, In production, Done or Problem, with who and when.
  The floor programs set it (`status.json` in the part folder); you can set
  it here too.
- **Sheets:** **Letter** (one page for each part: job, customer, machine,
  material, instructions, a picture of the art, the barcode and check
  boxes) or **4×6 Labels** (black only, for the Nelko thermal printer).
  All parts, or the parts of one machine. The PDF is saved in
  `jobs\<n>\sheets\` and opens; print it from there. A nest sheet that a
  design program saved for a part (`sheet.pdf`, GinkgoCut **Save to Job**)
  opens with **Nest Sheet**, its 4 × 6 label with **4×6 Label**.
- **Machines** are in Shop Settings > Machines.

## Mockups

The **Mockups** page of a job shows the product with the art where it
goes, on the front and the back. It is for the customer (to approve) and
for the floor (where to press or sew it).

- **Add Mockup:** a T-Shirt, a Long Sleeve, a Hoodie, a Cap, or a
  **Photo of the Product** (your own photos of the front and the back, from
  the files of the job; give the width of the product in the photo). A job
  can have many mockups (Copy makes one for another color).
- **Color:** the usual blank colors (white, black, heather gray, navy,
  royal, red, maroon, gold…) or any color.
- **Add Art** (above the front or the back) puts a picture or an SVG of the
  job at the usual place: Full Front, Full Back, a cap's front. Drag the
  art to move it (it snaps to the center line); drag its corner to size it.
  Or type the width and the place in inches. The buttons Left Chest, Right
  Chest, Full Front, Upper Back… set the usual size and place. Delete
  removes the selected art.
- The place is measured as the floor measures it: the top of the art below
  the collar (on a cap: above the bill) and the center from the middle,
  with the wearer's left and right.
- Each piece of art can belong to a **part**. The Letter job sheet of that
  part shows the mockup (front and back) with the size and place of its
  art, in place of the picture of the art.
- **Mockup Sheet** makes one Letter page for each mockup (front, back, the
  size and place of each piece of art, and a line for the customer's
  approval) in `jobs\<n>\mockups\`, and shows it in the sheet window to
  print.
- The mockups are part of the job record: save the job. Reorders (repeat
  items) keep them. An older Uji-Bridge drops the mockups when it saves
  the job, so install this version on every computer.

## Invoices and PayPal (U5)

- **Make Invoice** on an accepted quote (Quotes page), or **New Invoice**
  on the Invoices page (from any quote, or empty for a sale without a
  quote). The invoice has the lines and the total of the quote to the
  cent: the minimum charge and the rush fee are lines, and the tax of the
  quote stays. A draft can change (lines, tax exempt, due date, deposit,
  message).
- **Send with PayPal…**: PayPal emails the invoice to the customer with a
  Pay button (card or PayPal; no account needed) and a copy to the shop.
  The customer can pay the deposit first if the invoice allows it.
- **Paid or not:** Uji-Bridge asks PayPal every 10 minutes while it is
  open (**Check PayPal** asks now). The invoice shows Not paid, Partly paid
  or Paid with each payment; the job list shows "owes $…" or "paid", and
  the job filter has **Not paid**.
- **Record Payment…**: cash, check or card taken in the shop. If the
  invoice is at PayPal, the payment is recorded there too, so PayPal shows
  it as paid.
- **Open PDF**: the invoice to print or hand over, with what is paid, the
  balance and a code to scan with a phone to pay (the PayPal page of the
  invoice, or the shop's **Pay link**). **Mark Sent** if you gave a
  printed invoice. **Copy Pay Link** for a text message.
- **Cancel Invoice** (⋮): PayPal cancels it and tells the customer. A
  PayPal invoice that was never sent is taken off PayPal and can change
  again.

### PayPal setup (once)

1. Log in at <https://developer.paypal.com> with the shop's PayPal
   business account. **Apps & Credentials**, **Create App** (Merchant).
   Start in **Sandbox**: it gives test money and test buyer accounts.
2. Uji-Bridge: Shop Settings > PayPal. Paste the **Client ID** (it is
   saved on the job server for all computers), choose Sandbox, paste the
   **Secret** and click **Save Secret** (Windows Credential Manager on this
   computer only; do it on each computer that sends invoices), then **Test
   Connection**.
3. Send an invoice to a Sandbox buyer address, pay it at
   <https://www.sandbox.paypal.com> as that buyer, and see it turn Paid.
4. For real invoices: the Live app's Client ID and Secret, and **Live**.

Due days (0: on receipt), the deposit and the pay link are on the same
page.

## More windows

**New Window** (top bar, or Ctrl+Shift+W) opens another Uji-Bridge window;
right-click a job (or the ⋮ menu of a job) for **Open in New Window**. Each
window works on its own; a change in one shows in the others within 2
seconds. The window title has the job number and the customer, so the
windows are easy to tell apart on the taskbar.

## Files: preview, rename, move

- Click a file on the Files page: the **preview** is at the right
  (pictures, SVG drawings, emails and text files). PDF and AI files have no
  preview yet: **Open** shows them.
- **Drag a file onto a job** in the job list at the left to move it there;
  hold **Ctrl** to copy it.
- Right-click a file (or **More**): Open, **Show in Folder** (Explorer with
  the file selected; drag it from there into another program), **Rename**,
  **Copy to Job**, **Move to Job**, Remove. Rename keeps the parts that use
  the file right.
- **Use in Part** ticks the file as art of a part.

## Requests from the floor

The floor programs (GinkgoCutFL now; SumiFL, HanabiFL and ShokujoFL later)
have a **Request** button: the operator asks for something ("Need more red
vinyl", "Need a new blade", "Which size?"). The top bar shows **Requests
(n)** in orange; click it to see them, type an answer if you want ("A new
roll is on the shelf") and click **Done**. The operator sees the answer at
the machine. A request about a part also sets the part to **Request** with
its note on the Parts page; Problem notes show there too.

## Repeat items (reorders)

For the work that a customer orders again (for example 20 of the same
decal each time they run out):

1. Do the job once. Then **Save as Repeat Item** (top of the job): it keeps
   the title, the instructions, the parts, all the files and the lines of
   the accepted quote with the customer (`repeat\C1001\1\`).
2. Next time: the customer page shows **Repeat Items**; click
   **Reorder…**, change the quantities for this order if you need to, give
   a due date, and click **Make Job**. The new job has the parts, the art,
   the instructions and a draft quote at the customer's prices (materials
   and labor follow the quantity). The New Job window offers the repeat
   items of the customer too.

Remove moves an item to `repeat\<customer>\removed\`; nothing is deleted.

### Email setup (once on each computer)

1. In the Google account that sends quotes (for example `invoicing@` the
   shop domain), turn on 2-Step Verification.
2. Make an app password at <https://myaccount.google.com/apppasswords>.
3. In Uji-Bridge: Shop Settings > Email. Type the address, paste the app
   password, click **Save Password**, then **Send Test**.

The password is saved in Windows Credential Manager on that computer only,
never on the NAS.

Keys: Ctrl+N new job, Ctrl+Shift+N new customer, Ctrl+S save (the job, the
customer or the quote), Ctrl+F search, F5 read the server again, Ctrl+Shift+W new window.

Start options: `--server <folder>`, `--job <number>` with `--parts`,
`--quotes`, `--invoices`, `--files` or `--notes`, and `--shop-settings` (open a job, one
of its pages or Shop Settings at the start).

## Build

Needs Rust 1.95 or later (MSVC toolchain on Windows). The shared crate is
`..\..\Shared\shop-job`.

```bash
cargo run --release
```

Tests: `cargo test` here and in `..\..\Shared\shop-job`. Lints:
`cargo clippy --all-targets -- -D warnings`.

Windows installer (needs Inno Setup 6 or 7):

```bash
powershell -ExecutionPolicy Bypass -File tools/package-windows.ps1
```

## License

GPL-3.0-or-later, as the rest of the suite.
