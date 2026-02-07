# Ledger

A toy payment engine that processes transactions from a CSV file and outputs
client account states. Supports deposits, withdrawals, disputes, resolves, and chargebacks.

## Usage

```bash
cargo run -- transactions.csv > accounts.csv
```

Input format:

```csv
type, client, tx, amount
deposit, 1, 1, 10.0
withdrawal, 1, 2, 5.0
dispute, 1, 1,
resolve, 1, 1,
```

Output format:

```csv
client,available,held,total,locked
1,10.0,0,10.0,false
```

## Architecture

```md
src/
  main.rs              CLI entry point
  lib.rs               Module declarations
  engine.rs            Transaction processing logic
  domain/
    client.rs          Client balances and operations
    transactions.rs    Transaction types and validation
    issue.rs           Dispute state machine (Disputed -> Resolved | Chargedback)
  adapters/
    reader.rs          CSV deserialization
    writer.rs          CSV serialization to stdout
```

The engine iterates over CSV rows sequentially, applying each transaction to
in-memory client state. Invalid transactions are logged to stderr
and skipped without halting processing.

## Engine State

The engine holds three `HashMap`s that serve distinct purposes:

- **`clients`** (`ClientID -> Client`) — the live account state. Each client tracks
`available`, `held`, `total`, and `locked`. This is the output at the end.
- **`txs`** (`TransactionID -> Transaction`) — stores completed deposits and
withdrawals. Disputes, resolves, and chargebacks reference this map to look up
the original transaction and its amount. Without it, the engine wouldn't know
*what* is being disputed.
- **`issues`** (`TransactionID -> Issue`) — tracks dispute lifecycle
state per transaction. An `Issue` is a state machine
(`Disputed -> Resolved | Chargedback`) that prevents invalid transitions like
resolving twice or chargebacking after a resolve.

HashMaps give O(1) lookups by ID, which is what every operation needs:
deposits/withdrawals check for duplicate IDs, and disputes/resolves/chargebacks
look up the parent transaction and its issue state.

## Design Decisions

**Amounts use `rust_decimal::Decimal`** to avoid floating-point precision issues.
The spec requires up to 4 decimal places; Decimal handles this natively.

**Disputes are restricted to deposits.** A dispute holds funds pending investigation.
The balance mechanics (move from available to held) only make sense for deposits.
Disputing a withdrawal would require *crediting* the client, which is a
fundamentally different operation that would need its own flow.

**Duplicate transaction IDs are rejected.** If a deposit or withdrawal arrives with
an already-seen ID, the engine rejects it. This prevents double-processing and keeps
the transaction store consistent for later dispute lookups.

**Client ownership is enforced on all issue operations.** A client cannot dispute,
resolve, or chargeback a transaction belonging to a different client.
This is a security invariant that prevents cross-client interference.

**Errors don't halt the stream.** A malformed or invalid row is logged and skipped.
The engine continues processing remaining transactions and
outputs all client states at the end.

## Scaling to Concurrent TCP Streams

The current implementation is single-threaded and processes a CSV file sequentially.
In a production scenario receiving transactions from thousands of concurrent TCP
streams, the architecture would need to change:

**Client-level sharding.** Since transactions for different clients are independent,
the engine can be partitioned by `client_id`. Each shard owns a subset of clients
and processes their transactions sequentially, eliminating cross-shard contention.
A consistent hash on `client_id` routes incoming transactions to the correct shard.

**Per-shard sequential processing.** Within a shard, transactions must remain ordered
per-client to preserve correctness (e.g., a dispute must see the deposit it references).
An MPSC channel per shard receives transactions and a dedicated task processes
them in order. This keeps the core logic lock-free within each shard.

**Cross-client disputes.** The ownership check (`parent_tx.client == tx.client`)
means disputes never cross shard boundaries, which simplifies the concurrent
design significantly. Without this invariant, cross-shard coordination
(distributed locks or two-phase commits) would be required.

**Persistence.** The in-memory `HashMap` would be replaced with a durable store
(e.g., an embedded database per shard or a shared database with row-level locking
on client accounts) to survive restarts without replaying the full transaction log.

## AI Tooling

This project was developed with the assistance of **AI**. The AI was used for:

- **Test authoring** for all valid- **Test authoring** for all validation rules,
client operations, and edge cases
- **Refactoring** repeated validation patterns into helper methods
(`check_tx_ownership`, `check_duplicate_tx_id`)
- **Writing** part of this README

All code was reviewed and approved by a human before being committed.
The AI operated under the development guidelines defined,
following TDD practices and incremental changes.

```bash
cargo test
```

**Sample data.** `sample.csv` is included in the repo and exercises edge cases
end-to-end: insufficient withdrawals, duplicate disputes, chargebacks on locked
accounts, disputes on nonexistent transactions, zero-amount transactions, dispute
on withdrawals, re-disputes after resolve/chargeback, and max client ID (65535).
Run it and inspect both stdout (account states) and stderr (rejected transactions):

```bash
cargo run -- sample.csv
```
