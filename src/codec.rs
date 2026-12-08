use crate::Value;
use crate::error::{Result, corruption};

pub fn put_u8(buf: &mut Vec<u8>, v: u8) {
    buf.push(v);
}

pub fn put_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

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

// variable length
pub fn put_bytes_varint(buf: &mut Vec<u8>, b: &[u8]) {
    put_varint(buf, b.len() as u64);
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

pub fn put_varint(buf: &mut Vec<u8>, mut v: u64) {
    while v >= 128 {
        buf.push((v % 128) as u8 + 128);
        v /= 128;
    }
    buf.push(v as u8)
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

pub(crate) struct Decoder<'a> {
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

    pub fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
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

    pub fn varint(&mut self) -> Result<u64> {
        let mut result: u64 = 0;
        let mut shift = 0;
        loop {
            let byte = self.u8()?;
            if shift == 63 && byte > 1 {
                return Err(corruption("varint is too large for u64"));
            }

            result |= ((byte & 0x7F) as u64) << shift;
            if byte < 128 {
                return Ok(result); // "more" bit is 0: this was the last byte
            }
            shift += 7;
            if shift > 63 {
                return Err(corruption("varint is longer than 10 bytes"));
            }
        }
    }

    pub fn bytes_varint(&mut self) -> Result<&'a [u8]> {
        let n = self.varint()?;
        let n = usize::try_from(n).map_err(|_| corruption("length too large"))?;
        self.take(n)
    }
}

#[test]
fn u16_roundtrip() {
    let mut buf = Vec::new();
    put_u16(&mut buf, 300);
    assert_eq!(buf, vec![44, 1]);

    let mut d = Decoder::new(&buf);
    assert_eq!(d.u16().unwrap(), 300);
    assert!(d.is_empty());
}

#[test]
fn u16_needs_two_bytes() {
    let buf = vec![44];
    let mut d = Decoder::new(&buf);
    assert!(d.u16().is_err());
}

#[test]
fn varint_300_by_hand() {
    let mut buf = Vec::new();
    put_varint(&mut buf, 300);
    assert_eq!(buf, vec![172, 2]);
}

#[test]
fn varint_sizes() {
    let cases: [(u64, usize); 6] = [
        (0, 1),
        (127, 1),
        (128, 2),
        (300, 2),
        (16_383, 2),
        (16_384, 3),
    ];
    for (v, size) in cases {
        let mut buf = Vec::new();
        put_varint(&mut buf, v);
        assert_eq!(buf.len(), size, "{v} should take {size} bytes");
    }
    let mut buf = Vec::new();
    put_varint(&mut buf, u64::MAX);
    assert_eq!(buf.len(), 10);
}

#[test]
fn varint_roundtrip() {
    let mut values = vec![
        0,
        1,
        127,
        128,
        255,
        256,
        300,
        16_383,
        16_384,
        u32::MAX as u64,
        u64::MAX - 1,
        u64::MAX,
    ];
    for shift in 0..64 {
        values.push(1u64 << shift);
        values.push((1u64 << shift) - 1);
    }
    for v in values {
        let mut buf = Vec::new();
        put_varint(&mut buf, v);
        let mut d = Decoder::new(&buf);
        assert_eq!(d.varint().unwrap(), v);
        assert!(d.is_empty());
    }
}

#[test]
fn varint_bad_input_is_an_error() {
    assert!(Decoder::new(&[]).varint().is_err()); // nothing there
    assert!(Decoder::new(&[0x80]).varint().is_err()); // says "more", then ends
    assert!(Decoder::new(&[0xFF; 11]).varint().is_err()); // too long
    let mut too_big = vec![0xFF; 9];
    too_big.push(0x02); // would need 65 bits
    assert!(Decoder::new(&too_big).varint().is_err());
}

#[test]
fn varint_saves_space_for_short_keys() {
    let (mut fixed, mut var) = (Vec::new(), Vec::new());
    put_bytes(&mut fixed, b"cat");
    put_bytes_varint(&mut var, b"cat");
    assert_eq!(fixed.len(), 7); // 4-byte length + 3
    assert_eq!(var.len(), 4); // 1-byte length + 3
    assert_eq!(Decoder::new(&var).bytes_varint().unwrap(), b"cat");
}
