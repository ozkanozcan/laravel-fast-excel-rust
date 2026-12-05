use calamine::{Data, Ods, Reader};

use super::xlsx::{excel_date, number_value, text_value};
use super::{Book, ReadSeek};
use crate::error::{Error, Result};
use crate::value::{DateTime, Value};

pub(crate) struct OdsBook<'a> {
    workbook: Ods<Box<dyn ReadSeek + 'a>>,
}

impl<'a> OdsBook<'a> {
    pub(crate) fn new(reader: Box<dyn ReadSeek + 'a>) -> Result<Self> {
        Ok(Self {
            workbook: Ods::new(reader)?,
        })
    }
}

impl Book for OdsBook<'_> {
    fn sheet_names(&mut self) -> Result<Vec<String>> {
        Ok(self.workbook.sheet_names())
    }

    /// The ods reader loads one sheet at a time, so memory grows with the sheet, not the workbook.
    fn scan(&mut self, sheet: usize, visit: &mut dyn FnMut(usize, Vec<Value>) -> Result<bool>) -> Result<()> {
        let name = self
            .workbook
            .sheet_names()
            .get(sheet)
            .cloned()
            .ok_or_else(|| Error::SheetNotFound(format!("position {}", sheet + 1)))?;
        let range = self.workbook.worksheet_range(&name)?;
        let Some((first_row, first_column)) = range.start() else {
            return Ok(());
        };

        for (offset, cells) in range.rows().enumerate() {
            let mut row: Vec<Value> = Vec::with_capacity(first_column as usize + cells.len());
            row.resize(first_column as usize, Value::Null);
            row.extend(cells.iter().map(convert));
            // The range is a rectangle: drop the padding after the last cell with content.
            while row.last().is_some_and(Value::is_null) {
                row.pop();
            }
            if !visit(first_row as usize + offset + 1, row)? {
                break;
            }
        }

        Ok(())
    }
}

fn convert(data: &Data) -> Value {
    match data {
        Data::Empty => Value::Null,
        Data::Int(number) => Value::Int(*number),
        Data::Float(number) => number_value(*number),
        Data::String(text) => text_value(text),
        Data::Bool(flag) => Value::Bool(*flag),
        Data::DateTime(date) => excel_date(date),
        Data::DateTimeIso(text) => DateTime::parse(text).map_or_else(|| Value::String(text.clone()), Value::DateTime),
        Data::DurationIso(text) => Value::String(text.clone()),
        Data::Error(error) => Value::String(error.to_string()),
    }
}
