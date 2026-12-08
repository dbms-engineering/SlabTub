use super::*;
use crate::Value;
use crate::codec::{Decoder, put_entry, put_u32};
use crate::error::{Error, Result, corruption};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

const HEADER: usize = 8;

fn put(v: &str) -> Value {
    Value::Put(v.as_bytes().to_vec())
}

pub type Record = (Vec<u8>, Value);

pub struct Wal {
    file: File,
    sync: bool,
    poisoned: bool, // set after a failed write or sync
}

impl Wal {
    pub fn sync(&self) -> Result<()> {
        self.file.sync_data()?;
        Ok(())
    }

    pub fn open(path: &Path, sync: bool) -> Result<(Wal, Vec<Record>)> {
        let mut file = OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .open(path)?;
        let mut data = Vec::new();
        file.read_to_end(&mut data);

        let mut records = Vec::new();
        let mut pos = 0;
        while data.len() - pos >= HEADER {
            let len: usize = u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
            let crc = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap());
            let start = pos + HEADER;

            if len == 0 || data.len() - start < len {
                break;
            }

            let payload = &data[start..start + len];

            if crc32fast::hash(payload) != crc {
                break;
            }

            let mut decoder = Decoder::new(payload);

            let (key, value) = decoder.entry()?;
            if !decoder.is_empty() {
                return Err(corruption("Trailing bytes in WAL record"));
            }
            records.push((key.to_vec(), value.to_value()));
            pos = start + len;
        }
        if pos < data.len() {
            file.set_len(pos as u64)?;
            file.sync_all()?;
        }

        Ok((
            Wal {
                file,
                sync,
                poisoned: false,
            },
            records,
        ))
    }

    fn append(&mut self, key: &[u8], value: &Value) -> Result<()> {
        if self.poisoned {
            return Err(corruption(
                "WAL is unusable after an earlier write or fsync failure",
            ));
        }

        let mut payload = Vec::with_capacity(key.len() + 16);
        put_entry(&mut payload, key, value);
        let mut record = Vec::with_capacity(HEADER + payload.len());

        put_u32(&mut record, payload.len() as u32);
        put_u32(&mut record, crc32fast::hash(&payload));

        record.extend_from_slice(&payload);

        let result = self.file.write_all(&record).and_then(|_| {
            if self.sync {
                self.file.sync_data()
            } else {
                Ok(())
            }
        });

        if let Err(e) = result {
            self.poisoned = true;
            return Err(e.into());
        }

        Ok(())
    }
}

#[test]
fn zero_filed_tail_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.log");
    {
        let (mut wal, _) = Wal::open(&path, false).unwrap();
        wal.append(b"a", &put("1")).unwrap();
    }
    let mut data = std::fs::read(&path).unwrap();
    data.extend_from_slice(&[0u8; 64]);
    std::fs::write(&path, data).unwrap();
    let (_, records) = Wal::open(&path, false).unwrap();
    assert_eq!(records.len(), 1)
}
#[test]
fn every_possible_torn_page_recovers_the_prefix() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.log");
    {
        let (mut wal, _) = Wal::open(&path, false).unwrap();
        for i in 0..5 {
            wal.append(format!("key{i}").as_bytes(), &put("value"))
                .unwrap();
        }
    }
    let full = std::fs::read(&path).unwrap();
    let rec_len = full.len() / 5;
    for cut in 0..full.len() {
        std::fs::write(&path, &full[..cut]).unwrap();
        let (mut wal, recs) = Wal::open(&path, false).unwrap();
        assert_eq!(recs.len(), cut / rec_len, "cut at {cut}");
        // The tail was trimmed, so a new record lands right after the last good one.
        wal.append(b"new", &put("x")).unwrap();
        drop(wal);
        let (_, recs2) = Wal::open(&path, false).unwrap();
        assert_eq!(recs2.len(), cut / rec_len + 1);
        assert_eq!(recs2.last().unwrap().0, b"new");
    }

}

#[test]
fn records_survive_reopen(){
    let dir= tempfile::tempdir().unwrap();
    let path= dir.path().join("t.log");
    {
        let (mut wal, records)= Wal::open(&path,false ).unwrap();
        assert!(records.is_empty());
        wal.append(b"a", &put("1")).unwrap();
        wal.append(b"b", &Value::Delete).unwrap();
    }
    let (_, recs) = Wal::open(&path, true).unwrap();
    assert_eq!(recs, vec![(b"a".to_vec(), put("1")), (b"b".to_vec(), Value::Delete)]);
}