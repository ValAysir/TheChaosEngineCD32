//! Rob Northen compression, method 1.

use std::collections::HashMap;

const HEADER: usize = 18;
const MAX_UNPACKED: usize = 4 * 1024 * 1024;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum RncError {
    #[error("not an RNC method 1 file")]
    NotRnc,
    #[error("file is truncated")]
    Truncated,
    #[error("unpacked size {0} is too large")]
    TooLarge(usize),
    #[error("checksum mismatch in {0} data")]
    Checksum(&'static str),
    #[error("compressed stream is damaged")]
    Damaged,
}

pub fn is_packed(data: &[u8]) -> bool {
    data.starts_with(b"RNC\x01")
}

/// CRC-16/ARC.
pub fn crc16(data: &[u8]) -> u16 {
    data.iter().fold(0u16, |mut c, &b| {
        c ^= u16::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xA001 } else { c >> 1 };
        }
        c
    })
}

/// LSB-first bit reader over 16-bit little-endian words, with raw bytes
/// interleaved at the position of the last word fetched.
struct Bits<'a> {
    src: &'a [u8],
    pos: usize,
    buf: u64,
    count: u32,
}

impl<'a> Bits<'a> {
    fn new(src: &'a [u8]) -> Self {
        let mut bits = Bits { src, pos: 0, buf: 0, count: 16 };
        bits.buf = bits.word(0);
        bits
    }

    fn word(&self, at: usize) -> u64 {
        let byte = |i: usize| u64::from(self.src.get(i).copied().unwrap_or(0));
        byte(at) | byte(at + 1) << 8
    }

    fn read(&mut self, n: u32) -> usize {
        let value = (self.buf & ((1 << n) - 1)) as usize;
        self.buf >>= n;
        self.count -= n;
        if self.count < 16 {
            self.pos += 2;
            self.buf |= self.word(self.pos) << self.count;
            self.count += 16;
        }
        value
    }

    fn literals(&mut self, len: usize) -> Result<&'a [u8], RncError> {
        let end = self.pos.checked_add(len).ok_or(RncError::Damaged)?;
        let bytes = self.src.get(self.pos..end).ok_or(RncError::Damaged)?;
        self.pos = end;
        // Discard the look-ahead word and fetch it again after the literals.
        self.count -= 16;
        self.buf &= (1 << self.count) - 1;
        self.buf |= self.word(self.pos) << self.count;
        self.count += 16;
        Ok(bytes)
    }
}

/// Canonical Huffman table, keyed by (code length, code).
struct Huffman(HashMap<(u32, u32), u32>);

impl Huffman {
    fn read(bits: &mut Bits) -> Self {
        let n = bits.read(5);
        let lengths: Vec<u32> = (0..n).map(|_| bits.read(4) as u32).collect();
        let mut table = HashMap::new();
        let mut code = 0;
        for len in 1..=16 {
            for (symbol, _) in lengths.iter().enumerate().filter(|(_, &l)| l == len) {
                table.insert((len, code), symbol as u32);
                code += 1;
            }
            code <<= 1;
        }
        Huffman(table)
    }

    fn decode(&self, bits: &mut Bits) -> Result<usize, RncError> {
        let mut code = 0;
        for len in 1..=16 {
            code = (code << 1) | bits.read(1) as u32;
            if let Some(&symbol) = self.0.get(&(len, code)) {
                return match symbol {
                    0 | 1 => Ok(symbol as usize),
                    2..=17 => Ok((1 << (symbol - 1)) | bits.read(symbol - 1)),
                    _ => Err(RncError::Damaged),
                };
            }
        }
        Err(RncError::Damaged)
    }
}

pub fn unpack(data: &[u8]) -> Result<Vec<u8>, RncError> {
    if !is_packed(data) {
        return Err(RncError::NotRnc);
    }
    let header = data.get(..HEADER).ok_or(RncError::Truncated)?;
    let long = |at: usize| u32::from_be_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]]) as usize;
    let word = |at: usize| u16::from_be_bytes([header[at], header[at + 1]]);
    let (unpacked_len, packed_len) = (long(4), long(8));
    if unpacked_len > MAX_UNPACKED {
        return Err(RncError::TooLarge(unpacked_len));
    }
    let src = data[HEADER..].get(..packed_len).ok_or(RncError::Truncated)?;
    if crc16(src) != word(14) {
        return Err(RncError::Checksum("packed"));
    }

    let mut out = Vec::with_capacity(unpacked_len);
    let mut bits = Bits::new(src);
    bits.read(2);
    while out.len() < unpacked_len {
        // A valid stream never needs to read past its own end.
        if bits.pos > src.len() {
            return Err(RncError::Damaged);
        }
        let literal_table = Huffman::read(&mut bits);
        let distance_table = Huffman::read(&mut bits);
        let length_table = Huffman::read(&mut bits);
        let chunks = bits.read(16);
        for chunk in 0..chunks {
            let literal_len = literal_table.decode(&mut bits)?;
            if literal_len > unpacked_len - out.len() {
                return Err(RncError::Damaged);
            }
            if literal_len > 0 {
                out.extend_from_slice(bits.literals(literal_len)?);
            }
            if chunk + 1 < chunks {
                let distance = distance_table.decode(&mut bits)? + 1;
                let length = length_table.decode(&mut bits)? + 2;
                if distance > out.len() || length > unpacked_len - out.len() {
                    return Err(RncError::Damaged);
                }
                for _ in 0..length {
                    out.push(out[out.len() - distance]);
                }
            }
        }
    }
    if crc16(&out) != word(12) {
        return Err(RncError::Checksum("unpacked"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_is_arc() {
        assert_eq!(crc16(b"123456789"), 0xBB3D);
    }

    #[test]
    fn rejects_damaged_input() {
        assert!(unpack(b"RNC\x01").is_err());
        assert!(unpack(b"nope").is_err());
        let mut h = b"RNC\x01".to_vec();
        h.extend([0xFF; 14]); // absurd lengths
        assert!(unpack(&h).is_err());
    }

    /// Valid CRCs over garbage: must return an error, never panic or loop.
    #[test]
    fn garbage_with_good_packed_crc_is_an_error() {
        for fill in [0x00u8, 0x55, 0xAA, 0xFF] {
            let body = vec![fill; 64];
            let mut f = b"RNC\x01".to_vec();
            f.extend(1000u32.to_be_bytes());
            f.extend((body.len() as u32).to_be_bytes());
            f.extend([0, 0]);
            f.extend(crc16(&body).to_be_bytes());
            f.extend([0, 0]);
            f.extend(&body);
            assert!(unpack(&f).is_err(), "fill {fill:#x}");
        }
    }
}
