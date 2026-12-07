use crate::Value;
use crate::error::{Result, corruption};

pub fn put_u8(buf: &mut Vec<u8>, v: u8) {
    buf.push(v);
}

// pub fn put_u16(buf: &mut Vec<u8>, v: u16) {
//     buf.extend_from_slice(&v.to_le_bytes());
// }

pub fn put_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

pub fn put_64(buf: &mut Vec<u8>, v: u64) {
    buf.extend_from_slice(&v.to_le_bytes());
}

// Length prefixed bytes
pub fn put_bytes(buf: &mut Vec<u8>, b: &[u8]) {
    let len = u32::try_from(b.len()).expect("byte string longer than 4GiB");
    put_u32(buf, len);
    buf.extend_from_slice(b);
}

const TAG_PUT: u8 = 1;
const TAG_DELETE: u8 = 2;

// One-value key entry: [key][key: u8] [ value, only if tag is PUT]
pub fn put_entry(buf: &mut Vec<u8>, key: &[u8], value: &Value) {
    put_bytes(buf, key);
    match value {
        Value::Put(v) => {
            put_u8(buf, TAG_PUT);
            put_bytes(buf, v);
        }
        Value::Delete => put_u8(buf, TAG_DELETE),
    }
}

// A value that still point to the buf it was decoded from

pub enum ValueRef<'a> {
    Put(&'a [u8]),
    Delete,
}

impl ValueRef<'_> {
    pub fn to_value(&self) -> Value {
        match &self {
            ValueRef::Put(v) => Value::Put(v.to_vec()),
            ValueRef::Delete => Value::Delete,
        }
    }
}

struct Decoder<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Decoder<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Decoder { buf, pos: 0 }
    }

    pub fn is_empty(&self) -> bool {
        self.buf.len() == self.pos
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let left = self.buf.len() - self.pos;
        if left < n {
            return Err(corruption(format!(
                "need {n} bytes at offset {}, only left {left} ",
                self.pos
            )));
        }

        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    pub fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    pub fn bytes(&mut self) -> Result<&'a [u8]> {
        let n = self.u32()? as usize;
        self.take(n)
    }

    pub fn entry(&mut self) -> Result<(&'a [u8], ValueRef<'a>)> {
        let key = self.bytes()?;
        let value = match self.u8()? {
            TAG_PUT => ValueRef::Put(self.bytes()?),
            TAG_DELETE => ValueRef::Delete,
            t => return Err(corruption(format!("Invalid entry tag {t}"))),
        };

        Ok((key, value))
    }
}
