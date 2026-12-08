use crate::Value;
use crate::codec::{Decoder, put_entry, put_u32};
use crate::error::{Error, Result, corruption};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

const HEADER: usize = 8;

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
