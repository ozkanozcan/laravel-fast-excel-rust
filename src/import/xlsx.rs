use calamine::{DataRef, ExcelDateTime, Reader, Xlsx};

use super::{Book, ReadSeek};
use crate::error::{Error, Result};
use crate::value::{DateTime, Value};

pub(crate) struct XlsxBook<'a> {
    workbook: Xlsx<Box<dyn ReadSeek + 'a>>,
}

impl<'a> XlsxBook<'a> {
    pub(crate) fn new(reader: Box<dyn ReadSeek + 'a>) -> Result<Self> {
        Ok(Self {
            workbook: Xlsx::new(reader)?,
        })
    }
}

impl Book for XlsxBook<'_> {
    fn sheet_names(&mut self) -> Result<Vec<String>> {
        Ok(self.workbook.sheet_names())
    }

    /// Streams the sheet's XML, so a large sheet is never held in memory as a whole.
    fn scan(&mut self, sheet: usize, visit: &mut dyn FnMut(usize, Vec<Value>) -> Result<bool>) -> Result<()> {
        let name = self
            .workbook
            .sheet_names()
            .get(sheet)
            .cloned()
            .ok_or_else(|| Error::SheetNotFound(format!("position {}", sheet + 1)))?;
        let mut reader = self.workbook.worksheet_cells_reader(&name)?;

        let mut current: Option<u32> = None;
        let mut cells: Vec<Value> = Vec::new();
        while let Some(cell) = reader.next_cell()? {
            let (row, column) = cell.get_position();
            if current != Some(row) {
                if let Some(previous) = current
                    && !visit(previous as usize + 1, std::mem::take(&mut cells))?
                {
                    return Ok(());
                }
                current = Some(row);
            }
            let column = column as usize;
            if cells.len() <= column {
                cells.resize(column + 1, Value::Null);
            }
            cells[column] = convert(cell.get_value());
        }
        if let Some(last) = current {
            visit(last as usize + 1, cells)?;
        }

        Ok(())
    }
}

pub(crate) fn convert(data: &DataRef<'_>) -> Value {
    match data {
        DataRef::Empty => Value::Null,
        DataRef::Int(number) => Value::Int(*number),
        DataRef::Float(number) => number_value(*number),
        DataRef::String(text) => text_value(text),
        DataRef::SharedString(text) => text_value(text),
        DataRef::Bool(flag) => Value::Bool(*flag),
        DataRef::DateTime(date) => excel_date(date),
        DataRef::DateTimeIso(text) => {
            DateTime::parse(text).map_or_else(|| Value::String(text.clone()), Value::DateTime)
        }
        DataRef::DurationIso(text) => Value::String(text.clone()),
        DataRef::Error(error) => Value::String(error.to_string()),
    }
}

pub(crate) fn text_value(text: &str) -> Value {
    if text.is_empty() {
        Value::Null
    } else {
        Value::String(text.to_owned())
    }
}

/// A number with no fraction is an integer, as the PHP package reads it.
pub(crate) fn number_value(number: f64) -> Value {
    if number.fract() == 0.0 && number.abs() < 9.0e15 {
        Value::Int(number as i64)
    } else {
        Value::Float(number)
    }
}

pub(crate) fn excel_date(date: &ExcelDateTime) -> Value {
    if date.is_duration() {
        return Value::Float(date.as_f64());
    }
    // A value below one day has no date part: it is a time of day.
    if date.as_f64() < 1.0 {
        let (_, _, _, hour, minute, second, _) = date.to_ymd_hms_milli();
        return Value::String(format!("{hour:02}:{minute:02}:{second:02}"));
    }

    Value::DateTime(DateTime::from_excel(date.to_ymd_hms_milli()))
}
