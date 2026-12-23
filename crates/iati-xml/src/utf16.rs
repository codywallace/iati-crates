// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! XML with a UTF-16 BOM is decoded strictly, one bounded buffer at a time.
//! No replacement characters are inserted on malformed or truncated input.
//! The projection ships the same module. scripts/check.sh verifies parity.
use std::io::{self, BufRead, Read};

pub(crate) struct Utf16<R> {
    source: R,
    big_endian: bool,
    decoded: Vec<u8>,
    pos: usize,
}

impl<R: BufRead> Utf16<R> {
    pub(crate) fn new(source: R, big_endian: bool) -> Self {
        Self {
            source,
            big_endian,
            decoded: Vec::with_capacity(8192),
            pos: 0,
        }
    }

    fn unit(&mut self) -> io::Result<u16> {
        let mut pair = [0; 2];
        // An odd byte, or half of a surrogate pair, at the end of the input.
        self.source.read_exact(&mut pair).map_err(|e| {
            if e.kind() == io::ErrorKind::UnexpectedEof {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "UTF-16 input ends inside a character",
                )
            } else {
                e
            }
        })?;
        Ok(if self.big_endian {
            u16::from_be_bytes(pair)
        } else {
            u16::from_le_bytes(pair)
        })
    }
}

impl<R: BufRead> BufRead for Utf16<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.pos == self.decoded.len() {
            self.pos = 0;
            self.decoded.clear();
            // Finish the current code point even when a read splits a surrogate pair.
            let available = self.source.fill_buf()?.len().min(4096);
            let mut consumed = 0;
            while consumed < available {
                let first = self.unit()?;
                consumed += 2;
                let ch = if (0xd800..=0xdbff).contains(&first) {
                    let second = self.unit()?;
                    consumed += 2;
                    char::decode_utf16([first, second])
                        .next()
                        .and_then(std::result::Result::ok)
                } else {
                    char::from_u32(u32::from(first))
                }
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "unpaired UTF-16 surrogate")
                })?;
                self.decoded
                    .extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
            }
        }
        Ok(&self.decoded[self.pos..])
    }
    fn consume(&mut self, amt: usize) {
        self.pos += amt;
    }
}

impl<R: BufRead> Read for Utf16<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        let count = self.fill_buf()?.read(out)?;
        self.consume(count);
        Ok(count)
    }
}
