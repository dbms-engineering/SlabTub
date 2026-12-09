use crate::Value;
use std::collections::BTreeMap;
use std::ops;
use std::ops::Bound;

const ENTRY_OVERHEAD: i32 = 32; // always size things up

#[derive(Default)]
pub struct MemTable {
    size: usize,
    map: BTreeMap<Vec<u8>, Value>,
}

fn value_len(v: &Value) -> usize {
    match v {
        Value::Put(v) => v.len(),
        Value::Delete => 0,
    }
}

fn to_value(v: &Value) -> Value {
    match v {
        Value::Put(v) => Value::Put(v.to_vec()),
        Value::Delete => Value::Delete,
    }
}

impl MemTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn put(&mut self, key: &[u8], value: &Value) {
        let key_len = key.len();
        self.size += key_len + ENTRY_OVERHEAD as usize + value_len(value);
        if let Some(old) = self.map.insert(Vec::from(key), to_value(value)) {
            self.size = key_len + ENTRY_OVERHEAD as usize + value_len(&old);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn get(&self, key: &[u8]) -> Option<&Value> {
        self.map.get(key)
    }

    pub fn approximate_size(&self) -> usize {
        self.size
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn iterator(&self) -> impl Iterator<Item = (&[u8], &Value)> {
        self.map.iter().map(|(k, v)| (k.as_slice(), v))
    }

    // pub fn range_from(&self, start: &u8) -> impl Iterator<Item = (&[u8], &Value)> {
    //     self.map
    //         .range::<[u8], _>((Bound::Included(start), Bound::Unbounded))
    //         .map(|(k, v)| (k.as_slice(), v))
    // }
}

// WIP
