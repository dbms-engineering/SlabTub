mod bloom_filter;
mod codec;
mod db;
mod error;
mod manifest;
mod memtable;
mod merge;
mod sstable;
mod wal;

#[derive(PartialEq, Debug)]
pub enum Value {
    Put(Vec<u8>),
    Delete,
}

impl Value {
    pub fn into_option(self) -> Option<Vec<u8>> {
        match self {
            Value::Put(v) => Some(v),
            Value::Delete => None,
        }
    }
}

pub const MAX_KEY_SIZE: usize = 1024 * 64; // 64kb
pub const MAX_VALUE_SIZE: usize = 1024 * 1024 * 64; // 64mb
