// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Present every supported input encoding to the tokenizer as UTF-8.
//!
//! UTF-8 passes through untouched. UTF-16 is recognised by its byte order mark
//! and decoded strictly. Anything else is refused by name.
use crate::utf16::Utf16;
use std::io::{self, BufRead, Read};

pub(crate) enum Input<R> {
    /// Nothing has been read. The first bytes decide the decoder.
    Unread(Option<R>),
    Plain(R),
    Utf16(Utf16<R>, &'static str),
}

const MARK: &str = "invalid byte order mark";
const UTF32: &str = "UTF-32 input is not supported";
const UNMARKED: &str =
    "the input looks like UTF-16 without a byte order mark, which is not supported";

fn refused(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

/// A decoding fault reaches the tokenizer as an I/O error. Report it as what it is.
pub(crate) fn named(error: quick_xml::Error) -> crate::ParseError {
    use crate::ParseError;
    if let quick_xml::Error::Io(cause) = &error
        && cause.kind() == io::ErrorKind::InvalidData
    {
        let text = cause.to_string();
        for reason in [
            MARK,
            "unpaired UTF-16 surrogate",
            "UTF-16 input ends inside a character",
        ] {
            if text == reason {
                return ParseError::Invalid(reason);
            }
        }
        if text == UTF32 {
            return ParseError::Unsupported("encoding UTF-32".into());
        }
        if text == UNMARKED {
            return ParseError::Unsupported("encoding UTF-16 without a byte order mark".into());
        }
    }
    error.into()
}

impl<R: BufRead> Input<R> {
    pub(crate) fn new(source: R) -> Self {
        Input::Unread(Some(source))
    }

    /// The byte order named by the mark, when the input is being decoded from UTF-16.
    pub(crate) fn utf16(&self) -> Option<&'static str> {
        match self {
            Input::Utf16(_, order) => Some(order),
            _ => None,
        }
    }

    /// Look at the first bytes once and choose the decoder.
    fn open(&mut self) -> io::Result<()> {
        let Input::Unread(slot) = self else {
            return Ok(());
        };
        let Some(mut source) = slot.take() else {
            return Err(refused("the input could not be opened"));
        };
        let head = match source.fill_buf() {
            Ok(head) => [head.first().copied(), head.get(1).copied()],
            Err(e) => {
                *self = Input::Plain(source);
                return Err(e);
            }
        };
        let fault = match head {
            [Some(0xfe | 0xff), _] => {
                let mut mark = [0; 2];
                match source.read_exact(&mut mark) {
                    Ok(()) => match mark {
                        [0xfe, 0xff] => {
                            *self = Input::Utf16(Utf16::new(source, true), "UTF-16BE");
                            return Ok(());
                        }
                        // The same two bytes begin a UTF-32 mark, which continues with zeros.
                        [0xff, 0xfe] => {
                            match source.fill_buf().map(|next| next.starts_with(&[0, 0])) {
                                Ok(true) => refused(UTF32),
                                Ok(false) => {
                                    *self = Input::Utf16(Utf16::new(source, false), "UTF-16LE");
                                    return Ok(());
                                }
                                Err(e) => e,
                            }
                        }
                        _ => refused(MARK),
                    },
                    Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => refused(MARK),
                    Err(e) => e,
                }
            }
            // `<` with a zero byte beside it is UTF-16 without its mark.
            [Some(b'<'), Some(0)] | [Some(0), Some(b'<')] => refused(UNMARKED),
            [Some(0), Some(0)] => refused(UTF32),
            _ => {
                *self = Input::Plain(source);
                return Ok(());
            }
        };
        *self = Input::Plain(source);
        Err(fault)
    }
}

impl<R: BufRead> BufRead for Input<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.open()?;
        match self {
            Input::Unread(_) => Err(refused("the input could not be opened")),
            Input::Plain(source) => source.fill_buf(),
            Input::Utf16(source, _) => source.fill_buf(),
        }
    }
    fn consume(&mut self, amount: usize) {
        match self {
            Input::Unread(_) => {}
            Input::Plain(source) => source.consume(amount),
            Input::Utf16(source, _) => source.consume(amount),
        }
    }
}

impl<R: BufRead> Read for Input<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        let count = self.fill_buf()?.read(out)?;
        self.consume(count);
        Ok(count)
    }
}
