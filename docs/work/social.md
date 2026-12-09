# Social side work list

Checked against `8b5a9793` (2026-12-09). The social side (PR #243, merged 2026-12-01) ships behind
the `social` feature flag. "Journey N" is `docs/user-journeys.md`'s; "deferred N" is the list in
`crates/cadrs_org/README.md`.

## Open decisions

- ☐ Prices in credits only, or a currency as well. Default in use: a rate card's currency field
  stays, filled with `CRD` (`cadrs_org::quote::CREDITS`), and any other currency is paid in
  credits one for one (`organization/pricing.rs`, `org-rates-currency`).
- ☐ Who may spend an organization's credits. Default in use: owners and admins transfer and pay
  out, members see the balance and the history, a payout needs no second approval
  (`cadrs_app_social::credits::asker`).
- ☐ Whether an organization uses the faucet. Default in use: no (`book.rs` answers
  `why::FAUCET_PEOPLE`); people take credits and transfer them in.
- ☐ Material names outside the library. Default in use: a name that isn't listed can be typed
  (`organization::material_picker`'s `.typed(..)`).

## Credits

### ☐ No ledger: a payment is a signed note that the payee believes
`trusting::Trusting` is the only `Bank`; `cadrs_credits/tests/trusting.rs`'s
`a_note_is_believed_when_it_gives_never_when_it_takes` takes in credits a thief never had.

- **Wanted:** a `cadrs_credits::Bank` with a ledger, put in with
  `cadrs_app_social::credits::use_bank`; the screens, the order flow and `credits` unchanged. For
  Solana (the README's table): a wallet is the account's Ed25519 key as an address, the faucet a
  devnet airdrop and later a token mint, a transfer or payout a token transfer, a held payment an
  escrow program, a statement RPC queries, credits arriving an account subscription
  (`Event::Credited`); `Event::Tell`, `Event::Keep`, `receive` and `restore` go unused.
- **Done when:** that test's forged note is refused, and two devices of one account show one
  balance.
- **Known:** decided 2026-11-24 (`e5f7a4ce`): no bank node on the seed, each device keeps its own
  books (`book::Book`), an organization's in its document (`Op::Credits`). Two devices of one
  account each have a balance. Limits: 500 notes a day to a wallet, 4 KiB a note, 200 payments
  held by a payer and 20 for one payee, a statement lists the 200 largest holds.

### ◐ Who spends an organization's credits is the app's rule alone
`Op::Credits` needs `Role::Member` (`cadrs_org::Op::needs`) and its reducer arm checks size only,
so any member's device can write the wallet.

- **Wanted:** a member, or an admin who was removed, cannot spend, enforced where the wallet is
  kept.
- **Known:** owners and admins only is `cadrs_app_social::credits::asker`'s check. A member's
  device must still write what arrives (`credits::keep`, from `Event::Keep`).

### ☐ A note still waiting when cadrs closes is never sent
Unsent notes are `Credits::untold`, in memory (`cadrs_app_social/src/credits.rs`); over
`MAX_UNTOLD` (500) the oldest is dropped.

- **Wanted:** whoever was paid is told after a restart.

### ☐ No wire tests for credits
`crates/cadrs_credits/tests/` has `trusting.rs` only: no fixed bytes for a note (`write_note`) or
a kept `Effect`, and no test that a later `Kind` still reads (`#[serde(other)]`, `lib.rs`).

- **Wanted:** fixed-bytes and cross-version tests as `cadrs_org/tests/wire.rs` has.

### ☐ The phone page has no credits
`cadrs_mobile` does not depend on `cadrs_credits`: accepting a quote on the phone holds nothing,
so journeys 2 and 6 run end to end on the desktop app only.

- **Wanted:** balance, faucet and pay on the phone; Accept and pay holds the credits; signing for
  delivery on the phone releases them (journey 2 step 6).

### ☐ An organization's income by client and by order
The Overview shows what is in the wallet, received this month and held
(`wallet_ui::received_this_month`); nothing groups income.

## Left from PR #243

### ◐ Golden screenshot tests say nothing
`tests/golden/` (git-ignored, 3,147 files) has none newer than 2026-11-18. On 2026-11-23 every
comparison failed, the baselines being of an earlier interface (another top bar and layout); not
rerun since.

- **Open:** re-bless them (`CADRS_BLESS=1`)? Default in use: not done; scenarios are checked by
  their `Expect…` steps.

### ☐ PETG's library values are unchecked
`cadrs_core::material::LIBRARY`'s PETG (1270 kg/m³, ν 0.4, E 2.1 GPa, yield and ultimate 50 MPa)
was written from memory; `material.rs` is unchanged since `2d2f1615`.

- **Done when:** the figures match the Eastman Eastar 6763 data sheet.
- **Known:** Eastman's page gives no table to a fetch; MatWeb, makeitfrom and Curbell refuse one.
  It needs the PDF.

### ☐ The marketplace panel is hidden under 800 px
`cadrs_ui::responsive::HideBelow(800.0)` in `cadrs_app/src/landing_market.rs` (and the Public
documents panel with it, `landing_public.rs`).

- **Wanted:** a place for it on a narrow window.

### ☐ The social side is rated 9.2, short of 9.5
The last rating on record is review round 6's (2026-11-23, `docs/social-release-plan.md`, whose
goal is 9.5); rounds 7 and 8 (credits) and the material work have none.

### ☐ Documents still describe the bank node
`docs/user-journeys.md` says a bank peer keeps the ledger (line 41) and marks paying ✗ in
journeys 2, 4 and 6; `crates/cadrs_credits/README.md` names `-p cadrs_app --test credits_flow`
(it is `cadrs_app_social`'s); `crates/cadrs/src/main.rs:347` names "the bank" as a peer.

### ☐ Find a shop shows a stray scrollbar
While a dropdown's list is open over the dialog's footer (not verified).

## Organizations: deferred in the README

`crates/cadrs_org` is unchanged since `e5f7a4ce` (2026-11-24), so each stands as its README says.

### ☐ A listing costs nothing, and nothing judges one
Someone who keeps saying thousands of validly signed made-up shops crowds the marketplace
(deferred 1).

- **Wanted:** a cost to being listed or a way to vouch; reporting and hiding a listing.
- **Known:** the limits bound what strangers cost a device (60 new shops a minute,
  `directory::Intake`); blocking a client is by account, which a nuisance replaces.

### ☐ The organization's key lives on one device
No backup, transfer or rotation (deferred 2): lose the founding device and nobody can list the
organization, certify another device or sign its deliveries.

### ☐ A review cannot be checked by a stranger
`Op::Review` is written by a member's device from the client's letter, without the client's
signature (deferred 3); the marketplace shows no rating until it can be checked (journey 2).

### ☐ Quotes by hand
A quote comes from the rate card only (deferred 5).

- **Wanted:** a quote with lines a person writes, and one for a process the rate card doesn't
  price.

### ☐ A declined request stays in the log
Its document is let go a day later; the request is never removed (deferred 9).

### ☐ The log only grows
Every operation replays the whole log (`Session::write` clones and replays) and rewrites its file
(deferred 11); about 17 MB a day at the request ceilings.

- **Wanted:** a signed snapshot to start from, appending instead of rewriting, applying an
  operation without replaying the rest.

### ☐ An organization's document is kept in the clear
Members' devices hold the log unencrypted; letters are sealed in transit only (deferred 12).

- **Wanted:** encryption at rest and group keys.

## Designs for sale (journey 3)

Done when a seller earns credits from a design while offline and can see which design earned them.

### ☐ A document published as the organization
A shop's page lists the public documents of the devices that signed `directory::Publishes` for
it; each listing is still its device's (deferred 6).

### ☐ A price on a public document, and a free read-only preview
`cadrs_net::public`'s `Listing` has no price.

- **Wanted:** each document with pictures, a description and a price in credits, or free; a
  preview that opens read-only (journey 3 step 2).

### ☐ Buying: pay, then fork
- **Wanted:** the buyer pays, the seller's balance rises as it happens with a notification, and
  the buyer may fork the document and edit the copy (step 4); the purchase is kept so a new
  device of the buyer has it too.

### ☐ Delivery while the seller is offline
- **Wanted:** a seed or a mailbox holds the purchase.
- **Known:** the seed is already everyone's default mailbox for sealed letters
  (`tools/seed/README.md`).

### ☐ Buyers are not told of a new version
- **Wanted:** the seller releases a version; buyers are told and get it (journey 3 step 5).

### ☐ No sales dashboard
- **Wanted:** views, stars, sales and income by design (journey 3 step 6).

## Bill of materials, then buying (journeys 4 and 7)

### ☐ A BOM taken from an assembly into the organization's parts
An organization's part has a BOM typed as text (`org_tabs::parse_bom`); nothing reads an
assembly's (`cadrs_app::assembly::bom_panel`).

- **Wanted:** the assembly's lines with quantities as the organization's parts: sheet, bar,
  fasteners, bought-in parts (journey 4 step 3, journey 7 step 1).
- **Known:** `cadrs_org::BomLine` is `Material { material, sheets }`, `Part { part, quantity }` or
  `Bought { name, quantity }`.

### ☐ Requests for boards, bought-in parts and assemblies
Request a quote sends the open Part Studio's parts, measured for cutting (`request_quote.rs`,
`capability::PartSummary`).

### ☐ Ordering from a BOM
A request goes to one shop (`request_quote.rs`).

- **Wanted:** from the BOM in one go, the boards from a PCB shop, the enclosure from a machine
  shop and the screws from a supplier; one screen to follow the requests, each paid on acceptance
  and followed to delivery (journey 4 steps 4 and 5).

### ☐ Suppliers and purchase orders
An organization takes requests and cannot send one as a buyer; `cadrs_org::Op` has no supplier or
purchase order.

- **Wanted:** shortages become purchase orders grouped by supplier, each line priced; a supplier
  is an organization on cadrs; the order goes to it as a request and comes back confirmed with a
  date; paid on confirmation or on receipt, as agreed (journey 7 steps 3 and 4).

### ☐ Stock per location, of every kind, that follows what was used
Stock is sheets of a `Material` (name, thickness, sheet size) for the whole organization, and goes
down by a reservation's sheets when it is released as used (`Op::Release { used }`).

- **Wanted:** a location on each count (deferred 4); bar, fasteners and bought-in parts;
  low-stock warnings; stock down by what a job used (journey 6 step 6).
- **Known:** `Location` ids are what machines point at.

### ☐ Material needs by date: the shortage list
- **Wanted:** for the week's orders, what each needs from its parts and BOM, against stock per
  location and what is on order, as shortages by date (journey 7 steps 1 and 2).

### ☐ Receiving, batches and tracing
- **Wanted:** goods received against a purchase order, by location, with the supplier's batch
  number; stock goes up and a short delivery stays open; a faulty part traced to its batch, its
  supplier and the other orders that used it (journey 7 steps 5 and 6).
- **Done when:** a bad batch is traced in a minute (journey 7).

### ☐ Invoices and month-end summaries
No tax, no invoice numbers (deferred 7); the Overview's only figure over time is received this
month.

- **Wanted:** income, material used and what is low at month end (journey 6 step 7); invoices.

## From a CAM program to the shop floor (journeys 5 and 9)

### ☐ A CAM machine and program linked to the organization's machine and job
`cadrs_app_cam` does not depend on `cadrs_org`; a `cadrs_org::Job` is a request, a machine, a
start and minutes typed by hand.

- **Wanted:** the CAM machine is the organization's machine record; a program's machine time goes
  into the job on the schedule and into the quote (journey 5 step 7).
- **Done when:** the time on the schedule is the time the program took.

### ◐ Tool library, setup sheets and remaining stock, held against what a programmer expects
They exist (`cadrs_cam::tool::ToolLibrary`, `cadrs_cam::feeds`, `cadrs_core::cam::sheet`,
`cadrs_cam::dexel::TriDexel::compare`); no check of them against journey 5 is recorded, so what
is missing is unknown (not verified).

- **Wanted:** cutters, holders, stick-out, feeds and speeds by material; a setup sheet with
  tools, offsets and a picture of the fixture; remaining stock compared with the model (journey 5
  steps 2, 5 and 6).

### ☐ Work orders with operations in sequence, scheduled against capacity
A job is one machine and a time (`cadrs_org::Job`).

- **Wanted:** work orders whose operations run in sequence (cut, machine, deburr, inspect, pack),
  scheduled on machines against real capacity (journey 9 step 3).

### ☐ An operator's screen at the machine
- **Wanted:** the queue on a tablet at the machine, starting and finishing an operation,
  quantities good and scrapped, an issue raised with a photo (journey 9 step 4).
- **Known:** issues exist (`cadrs_org::quality`), opened from an order.

### ☐ Choosing a location for an order
- **Wanted:** which locations can make it (machines, capacity, material on hand), what each would
  cost and when; an order split across two (journey 9 step 2).

### ☐ No transfers of stock between locations
- **Wanted:** material moves between locations as transfers (journey 9 step 5).

## Many shops at once (journey 10)

### ☐ One request to several shops, the answers side by side
- **Wanted:** many parts to several shops at once, with drawings, material and inspection
  requirements; answers compared by price, lead time and each shop's record with the buyer
  (journey 10 steps 1 and 2).

### ☐ Awards across shops, and purchase orders with milestones
An order's payment is one hold, released when the delivery is signed for
(`cadrs_credits::order_hold`).

- **Wanted:** parts awarded across shops, each award a purchase order with milestones (30% of the
  credits on acceptance, 70% on delivery with inspection passed), held and released as each is
  met (journey 10 step 3).

### ☐ Subcontracting chains
- **Wanted:** a shop subcontracts (heat treatment, coating) through cadrs; the buyer sees who is
  in the chain for their parts, not what it cost (journey 10 step 4).

### ☐ A part's record
Jobs don't record what was made (deferred 8).

- **Wanted:** material certificate, batch, measured dimensions, who made and inspected it, any
  issue and how it was closed (journey 10 step 5).

### ☐ Holds across organizations when a batch is bad
- **Wanted:** every part from a bad batch, wherever it is, on hold within the hour (journey 10
  step 7).

## Engineering at scale (journey 8)

### ☐ Documents that belong to an organization
An organization is a business record; engineering documents belong to people and are shared one
by one.

### ☐ Teams, and permissions by team and document
`cadrs_org::Role` is Member, Admin or Owner for the whole organization (deferred 10).

- **Wanted:** teams with roles, each owning its documents; a contractor sees one subsystem and
  nothing else (journey 8 step 1); permissions by module and action.

### ☐ Change requests, approvals and releases
- **Wanted:** a change request says what, why and who must approve; approved, it becomes a
  released version; an assembly shows which released versions it uses and what is out of date;
  manufacturing sees what changed since the last release (journey 8 steps 3 to 5).

### ☐ BOM roll-up with mass and cost; where-used across the organization
- **Known:** an assembly's BOM totals mass (`assembly/bom_panel.rs`); Where used lists the tabs
  of the document and the library's documents that use a part (`assembly/where_used.rs`).

### ☐ No size test
Nothing runs an organization of hundreds of members and thousands of documents.

- **Known:** `shop_life::taking_a_request_costs_the_same_however_long_the_history` covers taking
  a request; a log of any size syncs a page at a time (`session::SYNC_BUDGET`).

## Shipments, carriers and dashboards (journeys 9 and 10)

### ☐ Shipments with a carrier
- **Wanted:** a carrier is an organization too, quotes and carries a shipment; each hand-over is
  signed, so custody is known at every step, to the customer's dock, where the delivery is signed
  for and the held payment released (journey 9 step 5, journey 10 step 6).

### ☐ Dashboards
The Overview has the listing checklist and the wallet's three figures.

- **Wanted:** orders late and at risk, machine use, scrap, open issues and stock value, by
  location and overall (journey 9 step 6).
- **Done when:** "where is this order and will it be on time" is answered for any order in any
  location from one screen.

## Outside the social side (journey 1; no list of its own yet)

### ◐ A guided first sketch, and hints offered unasked
The Profile inspector lists loose ends and the Constraint manager marks errors
(`sketch_diagnostics.rs`), both behind the sketch dialog's diagnostics icon; nothing guides a
first sketch or says unasked that a shape doesn't close or a dimension over-constrains.

- **Done when:** someone who has never used CAD has a dimensioned file in under ten minutes
  without reading documentation (journey 1).

### ◐ A sketch as SVG, and printed at 1:1
A sketch's menu exports DXF and DWG (`viewport-export-sketch`, `export_dialog::Fmt::FLAT`); there
is no SVG and no printing.
