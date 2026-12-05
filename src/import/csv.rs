use std::io::Read;

use encoding_rs_io::DecodeReaderBytesBuilder;

use super::Book;
use crate::error::{Error, Result};
use crate::format::CsvConfig;
use crate::value::Value;

pub(crate) struct CsvBook<'a> {
    reader: Option<Box<dyn Read + Send + 'a>>,
    delimiter: u8,
    enclosure: u8,
    encoding: &'static encoding_rs::Encoding,
}

impl<'a> CsvBook<'a> {
    pub(crate) fn new(config: &CsvConfig, reader: impl Read + Send + 'a) -> Result<Self> {
        let encoding = config.validate()?;

        Ok(Self {
            reader: Some(Box::new(reader)),
            delimiter: config.delimiter as u8,
            enclosure: config.enclosure as u8,
            encoding,
        })
    }
}

impl Book for CsvBook<'_> {
    fn sheet_names(&mut self) -> Result<Vec<String>> {
        Ok(vec!["Sheet1".to_owned()])
    }

    fn scan(&mut self, sheet: usize, visit: &mut dyn FnMut(usize, Vec<Value>) -> Result<bool>) -> Result<()> {
        if sheet != 0 {
            return Err(Error::SheetNotFound(format!("position {}", sheet + 1)));
        }
        let reader = self
            .reader
            .take()
            .ok_or_else(|| Error::Unsupported("a csv stream can be read only once".to_owned()))?;
        // The charset is decoded while streaming; a byte order mark overrides it and is removed.
        let decoded = DecodeReaderBytesBuilder::new()
            .encoding(Some(self.encoding))
            .bom_override(true)
            .build(reader);
        let mut csv = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .delimiter(self.delimiter)
            .quote(self.enclosure)
            .from_reader(decoded);

        let mut record = csv::StringRecord::new();
        let mut index = 0usize;
        while csv.read_record(&mut record)? {
            index += 1;
            let cells = record
                .iter()
                .map(|field| {
                    if field.is_empty() {
                        Value::Null
                    } else {
                        Value::String(field.to_owned())
                    }
                })
                .collect();
            if !visit(index, cells)? {
                break;
            }
        }

        Ok(())
    }
}
