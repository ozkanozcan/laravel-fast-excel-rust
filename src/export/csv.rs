use std::io::Write;

use encoding_rs::Encoding;

use super::{Backend, Prepared};
use crate::error::{Error, Result};
use crate::options::Options;

pub(crate) struct CsvBackend<'w> {
    out: Box<dyn Write + Send + 'w>,
    delimiter: char,
    enclosure: char,
    buffer: String,
    encoding: &'static Encoding,
    bom_pending: bool,
    started: bool,
}

impl<'w> CsvBackend<'w> {
    pub(crate) fn new(options: &Options, out: Box<dyn Write + Send + 'w>) -> Result<Self> {
        let encoding = options.csv.validate()?;
        // encoding_rs can only decode UTF-16; asking it to encode gives UTF-8, which would silently be wrong.
        if encoding.output_encoding() != encoding {
            return Err(Error::Encoding(format!(
                "{} cannot be written, only read",
                options.csv.encoding
            )));
        }

        Ok(Self {
            out,
            delimiter: options.csv.delimiter,
            enclosure: options.csv.enclosure,
            buffer: String::new(),
            encoding,
            bom_pending: options.csv.bom && encoding == encoding_rs::UTF_8,
            started: false,
        })
    }

    /// Sends the buffered records to the sink, converted to the target charset.
    fn drain(&mut self) -> Result<()> {
        if self.bom_pending {
            self.out.write_all(b"\xEF\xBB\xBF")?;
            self.bom_pending = false;
        }
        if self.encoding == encoding_rs::UTF_8 {
            self.out.write_all(self.buffer.as_bytes())?;
        } else {
            let (encoded, _, had_unmappable) = self.encoding.encode(&self.buffer);
            if had_unmappable {
                self.out.write_all(&encode_lossy(self.encoding, &self.buffer))?;
            } else {
                self.out.write_all(&encoded)?;
            }
        }
        self.buffer.clear();

        Ok(())
    }

    /// Appends one field, enclosed when it holds the delimiter, the enclosure or a line break. The enclosure inside
    /// a field is doubled.
    fn push_field(&mut self, field: &str) {
        let needs_enclosure = field.contains([self.delimiter, self.enclosure, '\n', '\r']);
        if needs_enclosure {
            self.buffer.push(self.enclosure);
            for character in field.chars() {
                if character == self.enclosure {
                    self.buffer.push(self.enclosure);
                }
                self.buffer.push(character);
            }
            self.buffer.push(self.enclosure);
        } else {
            self.buffer.push_str(field);
        }
    }
}

/// Characters the charset cannot represent become `?`, like PHP's `mb_convert_encoding`.
fn encode_lossy(encoding: &'static Encoding, text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut single = [0u8; 4];
    for character in text.chars() {
        let (bytes, _, unmappable) = encoding.encode(character.encode_utf8(&mut single));
        if unmappable {
            out.push(b'?');
        } else {
            out.extend_from_slice(&bytes);
        }
    }

    out
}

impl Backend for CsvBackend<'_> {
    fn start_sheet(&mut self, _name: &str, _widths: &[Option<f64>]) -> Result<()> {
        if self.started {
            return Err(Error::MultipleSheets(crate::Format::Csv));
        }
        self.started = true;

        Ok(())
    }

    fn write_row(&mut self, cells: &[Prepared]) -> Result<()> {
        for (index, cell) in cells.iter().enumerate() {
            if index > 0 {
                self.buffer.push(self.delimiter);
            }
            self.push_field(&cell.value.text());
        }
        // A record with a single empty field would be a blank line, which readers skip.
        if cells.len() == 1 && self.buffer.is_empty() {
            self.buffer.push(self.enclosure);
            self.buffer.push(self.enclosure);
        }
        self.buffer.push('\n');

        self.drain()
    }

    fn end_sheet(&mut self, _widths: &[Option<f64>]) -> Result<()> {
        Ok(())
    }

    fn finish(&mut self) -> Result<()> {
        // An export without rows still gets its byte order mark, so the file is valid.
        self.drain()?;
        self.out.flush()?;

        Ok(())
    }
}
