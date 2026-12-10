use crate::Value;
use crate::codec::{Decoder, put_64, put_bytes};
use crate::error::{Error, Result, corruption};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::os::unix::fs::FileExt;
use std::path::Path;

const BLOCK_SIZE: u16 = 4096;
const BLOOM_BITS_PER_KEY: u8 = 10;
const FOOTER_SIZE: u8 = 40;
const MAGIC: u64 = u64::from_le_bytes(*b"SLAB_TUB");

pub struct TableBuilder {
    out: BufWriter<File>,
    offset: u64,
    block: Vec<u8>,
    last_key: Vec<u8>,
    index: Vec<u8>,
    hashes: Vec<u64>,
    entries: u64,
}

impl TableBuilder{
    pub fn create(path:&Path){
        //
    }

    pub fn add(&mut self, key:&[u8], value:&Value)->Result<()>{

    }

    pub fn write_chunk(&mut self, data:&[u8])->Result<u64, u64>{
        //
    }

    pub fn finish_block(mut self)->Result<u64>{
        
    }
}
