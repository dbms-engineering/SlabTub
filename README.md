<p align="center"><img src="assets/hero.svg" width="100%" alt="SlabTub: an experimental LSM-tree storage engine"></p>

SlabTub is a key-value storage engine built the way LevelDB and RocksDB are: a write-ahead log, a sorted memtable,
immutable SSTables, Bloom filters and compaction.

We built it to learn how storage engines really work, so the code favours clarity over cleverness, and every claim it
makes is backed by a test.

**Experimental.** SlabTub is a learning project. Don't trust it with data you can't afford to lose.

## Quick start

```bash
git clone https://github.com/dbms-engineering/slabtub.git && cd slabtub
cargo test                                   # 29 tests
cargo run --release --example crash_test     # kill it 200 times, check nothing is lost
```

```rust
use slabtub::{Db, Options};

let db = Db::open("data", Options::default ()) ?;

db.put(b"user:42", b"Ada") ?;
assert_eq!(db.get(b"user:42")?, Some(b"Ada".to_vec()));

db.delete(b"user:42") ?;
let users = db.scan(b"user:", b"user;") ?;   // every key starting with "user:"
```

## How it works

**Writing.** Every `put` and `delete` is appended to the write-ahead log first, with a checksum, then applied to the
memtable, a sorted map in memory. A delete is stored as a *tombstone*, not removed, so it can hide older values on disk.

**Flushing.** When the memtable reaches 4 MB it is written out as an SSTable: an immutable, sorted file of 4 KB blocks
with an index, a Bloom filter and a footer. A fresh log takes over and the old one is deleted.

**Reading.** `get` checks the memtable, then each SSTable from newest to oldest. The first one that knows the key
answers, even if the answer is "deleted". Bloom filters skip most tables without touching the disk. `scan` merges every
source in key order with a heap, keeping the newest version of each key.

**Compacting.** Once there are four SSTables, they are merged into one. Overwritten values and tombstones are dropped,
since nothing older is left for them to hide.

**Recovering.** A small `MANIFEST` file names the live SSTables and the current log. Every flush and compaction commits
by replacing it atomically (write, fsync, rename, fsync the directory). On startup SlabTub loads the manifest, replays
the log, and deletes anything a crash left half-written.

## Design decisions

| Decision                                                  | Why                                                                                                                                                    |
|-----------------------------------------------------------|--------------------------------------------------------------------------------------------------------------------------------------------------------|
| Log first, memtable second                                | If we crash in between, the write is in the log and replay restores it. The other order could show a value that a crash then erases.                   |
| A checksum on every log record and every block            | A flipped bit becomes an error, never a wrong answer.                                                                                                  |
| Stop replay at the first bad log record, and cut the tail | A crash can tear the last record or leave zeros behind. Appending after damage would hide new writes behind it at the next recovery.                   |
| Refuse all writes after a failed write or fsync           | After an fsync error the kernel may have dropped the data, so retrying can falsely succeed. Stopping is the only safe answer.                          |
| Our own hash for Bloom filters                            | Filters live on disk. Rust's `DefaultHasher` may change between Rust versions, which would silently break every filter.                                |
| One manifest swap as the commit point                     | Flush and compaction touch several files. One atomic rename means a crash always leaves the old state or the new one, never a mix.                     |
| Merge every table at once                                 | Tombstones can only be dropped when nothing older exists anywhere. Merging everything makes that trivially true. Leveled compaction is on the roadmap. |

## On disk

```text
MANIFEST      [magic][next file id][wal id][count][table ids…][crc32]
000007.log    [len u32][crc32 u32][entry] [len][crc32][entry] …
000006.sst    [data block + crc32]… [bloom + crc32][index + crc32][footer: 5 × u64]
entry         [key len u32][key][tag u8: 1 put, 2 delete][value len u32][value]
```

Integers are little-endian. Byte strings are length-prefixed.

## What is tested

| Claim                                               | Test                                                                                                                     |
|-----------------------------------------------------|--------------------------------------------------------------------------------------------------------------------------|
| It behaves exactly like a sorted map                | Model test: random puts, deletes, gets, scans, flushes, compactions and reopens, checked against `BTreeMap` throughout   |
| No acknowledged write is lost when the process dies | `examples/crash_test.rs` kills the engine with `SIGKILL` at random moments, 200 times, often mid-flush or mid-compaction |
| That crash test can actually fail                   | Deleting the old log before the manifest commit, a real ordering bug, is caught on the second kill                       |
| A torn log never blocks recovery                    | The log is cut at every possible byte, then a zero-filled tail is appended                                               |
| Damage is reported, never hidden                    | Bytes are flipped across a table and every bit of the manifest. Each result must be correct or an error.                 |

[//]: # (## Performance)

[//]: # ()

[//]: # (200,000 keys of 16 bytes with 100-byte values, inserted in random order &#40;`cargo run --release --example bench`&#41;:)

[//]: # ()

[//]: # (| Operation                       |          Throughput |)

[//]: # (|---------------------------------|--------------------:|)

[//]: # (| `put`                           |       374,000 ops/s |)

[//]: # (| `put` with fsync on every write |         7,500 ops/s |)

[//]: # (| `get`, key present              |       531,000 ops/s |)

[//]: # (| `get`, key missing              |     4,754,000 ops/s |)

[//]: # (| full `scan`                     | 3,825,000 entries/s |)

Measured on a 2-vCPU cloud VM. The data fits in the page cache, so read these as relative numbers. Two things stand out:
fsync makes writes 50× slower, which is why group commit is next on the roadmap, and missing keys are 9× faster than
present ones because the Bloom filter answers without reading a block.

## Limitations

- One `RwLock` guards everything. A write, including its fsync, blocks readers, and flush and compaction block
  everything.
- Compaction rewrites the whole data set every time.
- No block cache, snapshots, sequence numbers or prefix compression.
- Linux and other Unix systems only.
- Tested against process crashes, not power loss. A killed process keeps the OS page cache, so a missing fsync would not
  show up.

## Roadmap

- [ ] Block cache
- [ ] Group commit, so concurrent writers share one fsync
- [ ] Background flush with an immutable memtable
- [ ] Sequence numbers and snapshots
- [ ] Leveled compaction in a background thread
- [ ] Prefix compression with restart points
- [ ] `io_uring` for multi-get and compaction reads
- [ ] Fault-injection tests for power loss

## Code

```text
src/
  db.rs         open, recover, put, get, delete, scan, flush, compact
  wal.rs        write-ahead log and recovery
  memtable.rs   sorted in-memory table
  sstable.rs    table builder, reader and iterator
  bloom_filter.rs      Bloom filter
  merge.rs      k-way merge, newest wins
  manifest.rs   atomic record of live files
  codec.rs      byte encoding shared by every file
tests/          whole-database and model-based tests
examples/       crash_test.rs, bench.rs
```

Start with `db.rs`: it calls everything else.

## Contributing

SlabTub follows the [DBMS Engineering Group Coding Style](https://style.dbms.engineering). Every change needs
`cargo test` and the crash test to pass, and a new test that fails without it.

## Further reading

- O'Neil et al., *The Log-Structured Merge-Tree (LSM-Tree)*, Acta Informatica, 1996
- Pillai et al., *All File Systems Are Not Created Equal*, OSDI 2014
- Rebello et al., *Can Applications Recover from fsync Failures?*, USENIX ATC 2020
- LevelDB's [implementation notes](https://github.com/google/leveldb/blob/main/doc/impl.md)
  and [table format](https://github.com/google/leveldb/blob/main/doc/table_format.md)

---

<sub>A <a href="https://dbms.engineering">DBMS Engineering Group</a> project.</sub>