# trame

A complete X12 EDI toolkit in Rust. Parse, validate, generate, transform, store, and transport — from raw bytes to database in one pipeline.

```
trame fake 837p --seed 42 | trame fmt
```

```
ISA*00*          *00*          *ZZ*METRO HEALTH NE*ZZ*PACIFIC CARE SY*260519*0007*U*00501*000000001*0*P*:~
  GS*HC*METRO HEALTH NETWORK*PACIFIC CARE SYSTEMS*20260519*0007*1*X*005010X222A1~
    ST*837*0001~
      BHT*0019*00*1703935056*20230414*0007*CH~
      NM1*41*2*METRO HEALTH NETWORK*****46*0281189718~
      PER*IC*METRO HEALTH NETWORK*TE*5551234567~
      NM1*40*2*PACIFIC CARE SYSTEMS*****46*345825536~
      HL*1**20*1~
      NM1*85*2*ACME HEALTH SERVICES*****XX*0281189718~
      N3*123 MAIN ST~
      N4*ANYTOWN*CA*90210~
      REF*EI*811414032~
      HL*2*1*22*0~
      SBR*P*18*******345825536~
      NM1*IL*1*HERNANDEZ*CHARLES****MI*ID93674426~
      CLM*007731762767*3405.97***22:B:1*Y*A*Y*I~
      HI*ABK:Z00.00~
      SV1*HC:99281*2671.01*UN*1***1~
      DTP*472*D8*20230414~
    SE*27*0001~
  GE*1*1~
IEA*1*000000001~
```

## Why this exists

Every X12 tool you can find today is either:

- **A SaaS product** that holds your data hostage behind an API
- **A single-purpose library** in one language that handles parsing but not validation, or validation but not generation
- **Abandoned** — last commit 2019, broken on modern runtimes
- **Proprietary** — $50K/year for an "EDI translator" that runs on a Windows VM

There is no comprehensive, open, fast, testable X12 toolkit. Trame is that toolkit.

## What it does

```bash
# Pretty-print any X12 file
trame fmt claim.edi

# Validate against HIPAA implementation guides
trame validate claim.edi

# Convert X12 to JSON (round-trippable)
trame to-json claim.edi > claim.json

# Convert back — byte-identical
trame from-json claim.json > roundtrip.edi

# Generate realistic test data
trame fake 837p --seed 42 --count 100

# Inspect interchange structure
trame info claim.edi

# Receive, validate, and persist to SQLite
trame receive claim.edi --db production.db

# Query stored interchanges
trame search --db production.db --status validated --sender "BCBS"

# View audit trail
trame audit 1 --db production.db
```

## Architecture

Nine crates. Each useful standalone. All composable.

```
trame-cli           CLI: 12 commands, zero external deps
trame-store         SQLite persistence, lifecycle, dedup, audit
trame-transport     FileTransport (directory-based), MemTransport (testing)
trame-validate      Schema-driven validation, 997/999 acknowledgment generation
trame-generate      Fluent document builders, deterministic fake data
trame-transform     X12 <-> JSON, custom parser/serializer, byte-identical round-trip
trame-schema        Grammar definitions for 837P, 835, 270, 997, 850
trame-wire          Zero-copy streaming parser, delimiter autodetect, writer
trame-dst           VOPR deterministic simulation testing framework
```

### trame-wire: Zero-copy parser

Parses X12 directly from `&[u8]`. No heap allocation during parsing. Delimiter autodetection from the ISA header.

```rust
use trame_wire::{Parser, parse_interchanges};

// Low-level: stream segments
let parser = Parser::new(raw_bytes)?;
for segment in parser {
    let seg = segment?;
    println!("{}: {} elements", seg.id_str().unwrap_or("?"), seg.element_count());
}

// High-level: full interchange tree
let interchanges = parse_interchanges(raw_bytes)?;
for ix in &interchanges {
    for group in &ix.groups {
        for txn in &group.transaction_sets {
            println!("{} — {} segments", txn.st.transaction_set_id, txn.segments.len());
        }
    }
}
```

### trame-schema: Grammar engine

Static schema definitions — zero allocation at lookup time. SchemaWalker state machine with qualifier-based loop disambiguation.

```rust
use trame_schema::{Registry, SchemaWalker};

let registry = Registry::new();
let schema = registry.lookup("837", "005010").unwrap();
let mut walker = SchemaWalker::new(schema);

// Feed segments, get structured events
for segment in parsed_segments {
    match walker.feed(segment.id(), qualifier) {
        WalkEvent::LoopStart { loop_id, .. } => println!("entering {loop_id}"),
        WalkEvent::SegmentMatch { .. } => { /* valid */ },
        WalkEvent::SegmentUnexpected { .. } => { /* error */ },
        WalkEvent::LoopEnd { .. } => { /* closing */ },
    }
}
```

Built-in schemas: **837P** (005010X222A1), **835** (005010X221A1), **270** (005010X279A1), **997**, **850** (004010).

### trame-validate: Validation + acknowledgments

```rust
use trame_validate::{validate, generate_997};
use trame_schema::Registry;

let registry = Registry::new();
let report = validate(raw_bytes, &registry);

if report.is_valid() {
    println!("valid");
} else {
    for err in &report.transaction_results[0].errors {
        println!("{}: {}", err.kind, err.message);
    }
}

// Generate 997 functional acknowledgment
let ack = generate_997(&report, "SENDER", "RECEIVER", "000000001", "1");
```

### trame-generate: Document builders

```rust
use trame_generate::InterchangeBuilder;

let x12 = InterchangeBuilder::new()
    .sender("ZZ", "SENDER")
    .receiver("ZZ", "RECEIVER")
    .date("260404").time("1200")
    .functional_group("HC", "SENDER", "RECEIVER", "005010X222A1")
        .transaction("837", |tx| {
            tx.segment("BHT", &["0019", "00", "12345", "20260404", "1200", "CH"])
              .segment("NM1", &["85", "2", "ACME MEDICAL", "", "", "", "", "XX", "1234567893"])
        })
    .build();
```

Deterministic fake data with Luhn-valid NPIs:

```rust
use trame_generate::FakeGenerator;

let mut gen = FakeGenerator::new(42);
let claim = gen.fake_837p(3);   // 3 service lines
let elig = gen.fake_270();
let ack = gen.fake_997();
```

### trame-transform: X12 to JSON and back

```rust
use trame_transform::{x12_to_json, json_to_x12};

let json = x12_to_json(raw_bytes)?;       // deterministic, pretty-printed
let roundtrip = json_to_x12(&json)?;      // byte-identical to original
assert_eq!(raw_bytes, &roundtrip[..]);
```

Zero external dependencies. Custom JSON parser and serializer with BTreeMap-ordered keys for deterministic output.

### trame-store: SQLite persistence

```rust
use trame_store::{Store, Direction, InterchangeStatus};

let store = Store::open("edi.db")?;

// Receive and persist
let record = store.receive(raw_bytes, Direction::Inbound)?;
println!("stored: #{}, control: {}", record.id, record.isa_control_number);

// Lifecycle management
store.update_status(record.id, InterchangeStatus::Validated)?;

// Duplicate detection (automatic — second receive of same ISA13 fails)

// Query
let results = store.query()
    .status(InterchangeStatus::Validated)
    .sender("BCBS")
    .date_range("20260101", "20260401")
    .limit(50)
    .execute()?;

// Audit trail
let trail = store.get_audit_trail(record.id)?;

// Trading partners
store.register_partner("Blue Cross", "ZZ", "BCBS001", Direction::Inbound)?;

// 997 correlation
store.correlate_ack(original_id, ack_id, "997", true)?;
```

WAL mode. Foreign keys. Indexed on every query-relevant column. Atomic receives with rollback.

### trame-transport: Send and receive files

```rust
use trame_transport::{FileTransport, Transport, Envelope};

// Directory-based transport (how most real EDI works)
let transport = FileTransport::with_base_dir("/edi")?;
// Creates: /edi/inbox/  /edi/outbox/  /edi/archive/  /edi/error/

// Send
transport.send(&Envelope {
    message_id: "MSG001".into(),
    sender: "US".into(),
    receiver: "PARTNER".into(),
    content_type: "application/edi-x12".into(),
    payload: x12_bytes,
    metadata: vec![],
})?;

// Receive (poll inbox)
if let Some(envelope) = transport.receive()? {
    process(&envelope.payload);
    transport.acknowledge(&envelope.message_id)?; // moves to archive
}
```

### trame-dst: Deterministic simulation testing

Every parser bug is reproducible with a single `u64` seed.

```rust
use trame_dst::prng::SplitMix64;
use trame_dst::fault::{FaultInjector, FaultProfile};

let mut rng = SplitMix64::new(seed);

// Generate random X12, mutate it, verify the parser never panics
// 100 seeds x 50 docs = 5,000 documents, 40,000 mutations, 0 panics
```

The VOPR framework provides:
- **SplitMix64 PRNG** with fork hierarchy for independent streams
- **32 fault types** across storage, network, process, clock, and composite categories
- **9-phase simulation loop** with configurable fault probability
- **Shrinking** — minimize failing inputs to the smallest reproduction
- **CI tiers** — Commit (10K ticks) through PreRelease (100M ticks)

## Testing

387 tests. Zero failures.

```
trame-dst           130 tests    VOPR framework, PRNG, fault injection, simulation
trame-wire           69 tests    Parser, segments, envelopes, interchange, writer, VOPR fuzz
trame-transform      60 tests    JSON parser/serializer, round-trip, VOPR verification
trame-generate       31 tests    Builders, fake data, round-trip validation
trame-validate       25 tests    Validation engine, 997 generation, round-trip
trame-store          24 tests    SQLite CRUD, dedup, lifecycle, queries, audit
trame-transport      23 tests    File transport, mem transport, trait compliance
trame-schema         21 tests    Registry, walker, loop disambiguation
```

The VOPR fuzz suite generates 5,000 random X12 documents, applies 40,000 mutations (bit flips, truncation, delimiter swaps, byte insertion/deletion), and verifies six properties hold for every input:

1. **No panic** — the parser never crashes on any input
2. **Round-trip** — parse then write produces identical bytes
3. **Determinism** — same input always produces same output
4. **Delimiter consistency** — detection is stable
5. **Segment bound** — can't produce more segments than input bytes
6. **Zero-copy correctness** — all references point within the source buffer

## Building

```bash
cargo build --workspace            # debug
cargo build --workspace --release  # optimized
cargo test --workspace             # run all 387 tests
cargo run --bin trame -- help      # run the CLI
```

Requires Rust 1.85.0+ (edition 2024).

## Dependencies

The runtime dependency tree:

```
trame-wire          0 deps    (only std)
trame-schema        0 deps    (only std + trame-wire)
trame-dst           0 deps    (only std)
trame-transform     0 deps    (only std + trame-wire)
trame-generate      0 deps    (only std + trame-wire + trame-schema + trame-dst)
trame-validate      0 deps    (only std + trame-wire + trame-schema)
trame-transport     0 deps    (only std + trame-wire)
trame-store         1 dep     (rusqlite with bundled SQLite)
trame-cli           0 deps    (only std + workspace crates)
```

One external dependency in the entire workspace. It compiles SQLite from C source into the binary — no runtime linking, no system library required.

## License

Trame uses a dual-license model:

**Apache-2.0** — Parser, schemas, testing framework, CLI:
`trame-wire`, `trame-dst`, `trame-schema`, `trame-cli`

**BSL-1.1** — Validation, generation, transformation, storage, transport:
`trame-validate`, `trame-generate`, `trame-transform`, `trame-store`, `trame-transport`

BSL-licensed crates convert to Apache-2.0 on **2030-04-05**. Until then, production use requires a commercial license. Evaluation, development, and testing are free.

See [LICENSE-APACHE](LICENSE-APACHE) and [LICENSE-BSL](LICENSE-BSL) for full terms.

## Status

v0.1.0. The API is not yet stable. Everything works, everything is tested, but the schema coverage is still expanding and some transaction sets have abbreviated loop definitions.

Born from building healthcare claims infrastructure and wondering why every X12 tool was either broken, abandoned, or behind a paywall.
