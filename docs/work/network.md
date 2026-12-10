# Public network work list

Checked against `8b5a9793` (2026-12-09). Public documents have two protocols: `cadrs/public/1`,
where every peer holds the whole catalog (which stops working at tens of thousands of peers), and
`cadrs/public/2` beside it (`cadrs_net::public::{search, blocks, wire}`, `ac7ae9ca`): a signed
search that spreads peer to peer, and downloads in 256 kB blocks checked against the listing's
hash. Every peer still answers the first.

### ☐ The seed may not answer searches
cadrs's own seed (`cadrs_net::public::DEFAULT_SEEDS`, on the Unraid server) answers
`cadrs/public/2` only from a build at or after `ac7ae9ca`; which build it runs is not known here
(not verified).

- **Done when:** `cadrs --public-search <text>` on a peer that knows only the seed lists what the
  seed keeps.
- **Known:** the update is `tools/seed/README.md`'s; `docker logs cadrs-seed` shows what it keeps.

### ☐ The Public documents panel shows the catalog, not a search of the network
`public::search` is called by `crates/cadrs/src/public_cli.rs` and `cadrs_net/tests/search.rs`
only; the panel (`cadrs_app/src/landing_public.rs`, `collab/public.rs`) filters the catalog it
holds.

- **Wanted:** the panel's search asks the network.
- **Known:** a search is signed by the asker, has an id (time and nonce), the chain of peers it
  passed and a hop limit (`DEFAULT_HOPS` 4, `MAX_HOPS` 6); each peer answers from what it knows
  and passes it to four others (`wire::FANOUT`); a `Hit` names who holds the bytes.

### ☐ Nothing keeps enough copies
Only a seed fetches and keeps every revision it hears of (`public::KeepAll`); nobody counts a
document's holders.

- **Wanted:** each peer chooses to keep records only or whole documents; records reach a set
  share of the network and a document a set number of holders; peers are asked to take more when
  there are too few.

### ☐ The seed fetches whole revisions, not blocks
`fetch_for_seed` (`cadrs_net/src/public.rs`) calls `start_revision`, the first protocol's fetch.

### ☐ No test with a live peer that sends a true manifest and false bytes
A changed block is refused in a unit test only
(`blocks::tests::a_changed_block_a_changed_manifest_and_another_hash_are_all_refused`).

- **Known:** `tests/search.rs`'s
  `a_download_is_resumed_with_the_blocks_it_had_and_a_changed_copy_is_passed_over` has a peer
  whose own copy went wrong, which then sends nothing.

### ☐ Stars and holders in an answer are the answering peer's word
`search::Hit`'s `stars` and `sources` are taken as said.

- **Wanted:** checked, or weighed by who said so.
- **Known:** only signed stars count in a directory; a block from a false holder fails its hash.
