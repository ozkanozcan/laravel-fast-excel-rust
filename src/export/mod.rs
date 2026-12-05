//! The export pipeline: option handling shared by every format, and the format backends.

mod csv;
mod ods;
mod xlsx;

use std::io::{Seek, Write};

use crate::error::{Error, Result};
use crate::format::{Format, ValueFormat};
use crate::options::Options;
use crate::row::{IntoRow, Row};
use crate::style::Style;
use crate::value::{DateTime, Value};

/// A cell ready to be written.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Prepared {
    pub value: CellValue,
    pub style: Option<Style>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CellValue {
    Empty,
    Text(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    DateTime(DateTime),
    Formula(String),
}

impl CellValue {
    /// The text a cell has in csv.
    pub(crate) fn text(&self) -> std::borrow::Cow<'_, str> {
        use std::borrow::Cow;
        match self {
            Self::Empty => Cow::Borrowed(""),
            Self::Text(text) => Cow::Borrowed(text),
            Self::Int(number) => Cow::Owned(number.to_string()),
            Self::Float(number) => Cow::Owned(number.to_string()),
            Self::Bool(true) => Cow::Borrowed("1"),
            Self::Bool(false) => Cow::Borrowed(""),
            Self::DateTime(value) => Cow::Owned(value.to_string()),
            Self::Formula(formula) => Cow::Owned(format!("={formula}")),
        }
    }
}

/// The destination of rows in one format.
pub(crate) trait Backend {
    /// Starts a sheet. `widths` holds the explicitly set column widths (characters, `None` for default).
    fn start_sheet(&mut self, name: &str, widths: &[Option<f64>]) -> Result<()>;
    fn write_row(&mut self, cells: &[Prepared]) -> Result<()>;
    /// Ends the sheet. `widths` holds the final widths: explicit ones, else measured ones.
    fn end_sheet(&mut self, widths: &[Option<f64>]) -> Result<()>;
    fn finish(&mut self) -> Result<()>;
}

/// A writer that can seek and move between threads, what xlsx and ods need.
pub trait SeekWrite: Write + Seek + Send {}

impl<T: Write + Seek + Send> SeekWrite for T {}

/// Writes rows to a file, a buffer or a stream one at a time, with every export option of [`FastExcel`](crate::FastExcel)
/// applied. It is the push counterpart of [`FastExcel::export`](crate::FastExcel::export): use it when rows arrive
/// from an async cursor or any source an iterator cannot wrap.
///
/// ```
/// use std::io::Cursor;
/// use laravel_fastexcel::{FastExcel, Format, row};
///
/// # fn main() -> laravel_fastexcel::Result<()> {
/// let mut buffer = Cursor::new(Vec::new());
/// let mut writer = FastExcel::new().exporter(Format::Xlsx, &mut buffer)?;
/// writer.start_sheet("Users")?;
/// writer.write_row(row! { "id" => 1, "name" => "Jane" })?;
/// writer.finish()?;
/// assert!(buffer.into_inner().starts_with(b"PK"));
/// # Ok(())
/// # }
/// ```
pub struct Exporter<'w> {
    options: Options,
    backend: Box<dyn Backend + 'w>,
    format: Format,
    started: usize,
    names: Vec<String>,
    sheet: Option<SheetState>,
}

#[derive(Default)]
struct SheetState {
    header_done: bool,
    widths: Vec<f64>,
    buffered: Vec<Row>,
}

impl<'w> Exporter<'w> {
    pub(crate) fn new(options: Options, format: Format, writer: impl SeekWrite + 'w) -> Result<Self> {
        options.check()?;
        let backend: Box<dyn Backend + 'w> = match format {
            Format::Xlsx => Box::new(xlsx::XlsxBackend::new(&options, Box::new(writer))),
            Format::Ods => Box::new(ods::OdsBackend::new(&options, Box::new(writer))?),
            Format::Csv => Box::new(csv::CsvBackend::new(&options, Box::new(writer))?),
        };

        Ok(Self {
            options,
            backend,
            format,
            started: 0,
            names: Vec::new(),
            sheet: None,
        })
    }

    pub(crate) fn new_csv(options: Options, writer: impl Write + Send + 'w) -> Result<Self> {
        options.check()?;
        let backend = Box::new(csv::CsvBackend::new(&options, Box::new(writer))?);

        Ok(Self {
            options,
            backend,
            format: Format::Csv,
            started: 0,
            names: Vec::new(),
            sheet: None,
        })
    }

    /// Starts a sheet and ends the previous one. An empty name gives `Sheet1`, `Sheet2`, and so on.
    ///
    /// # Errors
    ///
    /// [`Error::MultipleSheets`] for a second sheet of a csv, [`Error::InvalidOption`] for a name already used, and
    /// whatever the format rejects in a sheet name (xlsx: longer than 31 characters, or containing `[ ] : * ? / \`).
    pub fn start_sheet(&mut self, name: impl Into<String>) -> Result<()> {
        self.end_sheet()?;
        if self.format == Format::Csv && self.started > 0 {
            return Err(Error::MultipleSheets(Format::Csv));
        }
        let mut name = name.into();
        if name.is_empty() {
            name = format!("Sheet{}", self.started + 1);
        }
        let lower = name.to_lowercase();
        if self.names.contains(&lower) {
            return Err(Error::InvalidOption(format!("duplicate sheet name `{name}`")));
        }
        let widths = self.explicit_widths();
        self.backend.start_sheet(&name, &widths)?;
        self.names.push(lower);
        self.started += 1;
        self.sheet = Some(SheetState::default());

        Ok(())
    }

    /// Writes one row. The first row of a sheet also writes the header row, unless the rows are positional or
    /// [`FastExcel::without_headers`](crate::FastExcel::without_headers) is set. Starts `Sheet1` when no sheet was
    /// started.
    ///
    /// # Errors
    ///
    /// Anything the format backend reports, such as the row limit of xlsx.
    pub fn write_row(&mut self, row: impl IntoRow) -> Result<()> {
        if self.sheet.is_none() {
            self.start_sheet("")?;
        }
        let row = self.hide(row.into_row());
        if self.options.transpose {
            self.sheet
                .as_mut()
                .expect("a sheet was started above")
                .buffered
                .push(row);

            return Ok(());
        }

        self.emit(row)
    }

    /// Ends the last sheet and finishes the file. Dropping an exporter without calling this leaves the output
    /// incomplete.
    ///
    /// # Errors
    ///
    /// Anything the format backend reports while finalizing the file.
    pub fn finish(mut self) -> Result<()> {
        if self.started == 0 {
            self.start_sheet("")?;
        }
        self.end_sheet()?;

        self.backend.finish()
    }

    fn emit(&mut self, row: Row) -> Result<()> {
        let state = self.sheet.as_mut().expect("a sheet is started");
        if self.options.with_header && !state.header_done && !row.is_positional() {
            let header = self.prepare_header(row.keys());
            self.measure(&header);
            self.backend.write_row(&header)?;
        }
        self.sheet.as_mut().expect("a sheet is started").header_done = true;

        let cells = self.prepare_row(row);
        self.measure(&cells);

        self.backend.write_row(&cells)
    }

    fn end_sheet(&mut self) -> Result<()> {
        let Some(mut state) = self.sheet.take() else {
            return Ok(());
        };
        if self.options.transpose {
            self.sheet = Some(SheetState::default());
            for row in transposed(std::mem::take(&mut state.buffered), self.options.with_header) {
                self.emit(row)?;
            }
            state = self.sheet.take().expect("restored above");
        }
        let widths = self.final_widths(&state);

        self.backend.end_sheet(&widths)
    }

    fn hide(&self, row: Row) -> Row {
        let Some(prefix) = self.options.hide_prefix.as_deref() else {
            return row;
        };
        if row.is_positional() || !row.keys().iter().any(|key| key.starts_with(prefix)) {
            return row;
        }
        let pairs = row.into_iter_cells().filter(|(key, _)| !key.starts_with(prefix));

        Row::from_pairs(pairs)
    }

    fn prepare_header(&self, keys: &[String]) -> Vec<Prepared> {
        keys.iter()
            .enumerate()
            .map(|(index, key)| Prepared {
                value: CellValue::Text(key.clone()),
                style: layered(
                    self.options.header_style.as_ref(),
                    self.options.header_column_styles.get(&index),
                    None,
                ),
            })
            .collect()
    }

    fn prepare_row(&self, row: Row) -> Vec<Prepared> {
        let keys = row.shared_keys().cloned();
        row.into_cells()
            .into_iter()
            .enumerate()
            .map(|(index, cell)| {
                let key = keys.as_ref().and_then(|keys| keys.get(index)).map(String::as_str);
                let style = layered(
                    self.options.rows_style.as_ref(),
                    self.options.column_styles.get(&index),
                    cell.style.as_deref(),
                );
                Prepared {
                    value: self.cell_value(cell.value, key),
                    style,
                }
            })
            .collect()
    }

    fn cell_value(&self, value: Value, key: Option<&str>) -> CellValue {
        let format = key
            .and_then(|key| self.options.column_formats.get(key).copied())
            .or(self.options.string_values.then_some(ValueFormat::String));

        let value = match (format, value) {
            (Some(ValueFormat::String), Value::Int(number)) => Value::String(number.to_string()),
            (Some(ValueFormat::String), Value::Float(number)) => Value::String(number.to_string()),
            (Some(ValueFormat::Number), Value::String(text)) => numeric(&text).unwrap_or(Value::String(text)),
            (_, value) => value,
        };

        match value {
            Value::Null => CellValue::Empty,
            Value::Bool(flag) => CellValue::Bool(flag),
            Value::Int(number) => CellValue::Int(number),
            Value::Float(number) if number.is_finite() => CellValue::Float(number),
            Value::Float(_) => CellValue::Empty,
            Value::DateTime(value) => CellValue::DateTime(value),
            Value::Formula(formula) => {
                CellValue::Formula(formula.strip_prefix('=').map_or(formula.clone(), str::to_owned))
            }
            Value::String(text) => {
                if !self.options.escape_formulas && text.len() > 1 && text.starts_with('=') {
                    CellValue::Formula(text[1..].to_owned())
                } else {
                    CellValue::Text(text)
                }
            }
        }
    }

    fn measure(&mut self, cells: &[Prepared]) {
        if self.options.auto_size.is_none() {
            return;
        }
        let Some(state) = self.sheet.as_mut() else { return };
        if state.widths.len() < cells.len() {
            state.widths.resize(cells.len(), 0.0);
        }
        for (index, cell) in cells.iter().enumerate() {
            let style = cell.style.as_ref();
            if style.is_some_and(|style| style.wrap_text == Some(true)) {
                continue;
            }
            let width = display_length(&cell.value) * font_scale(style);
            if width > state.widths[index] {
                state.widths[index] = width;
            }
        }
    }

    fn explicit_widths(&self) -> Vec<Option<f64>> {
        explicit_widths(&self.options)
    }

    fn final_widths(&self, state: &SheetState) -> Vec<Option<f64>> {
        let mut widths = self.explicit_widths();
        if let Some(auto) = self.options.auto_size {
            if widths.len() < state.widths.len() {
                widths.resize(state.widths.len(), None);
            }
            for (index, measured) in state.widths.iter().enumerate() {
                if widths[index].is_none() && *measured > 0.0 {
                    let width = (measured + 2.0).clamp(auto.min, auto.max);
                    widths[index] = Some((width * 100.0).round() / 100.0);
                }
            }
        }

        widths
    }
}

impl std::fmt::Debug for Exporter<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Exporter")
            .field("format", &self.format)
            .field("sheets", &self.started)
            .finish_non_exhaustive()
    }
}

/// The explicitly set column widths as a list by 0-based column.
pub(crate) fn explicit_widths(options: &Options) -> Vec<Option<f64>> {
    let mut widths: Vec<Option<f64>> = Vec::new();
    for (first, last, width) in &options.column_widths {
        if widths.len() < *last {
            widths.resize(*last, None);
        }
        for slot in &mut widths[first - 1..*last] {
            *slot = Some(*width);
        }
    }

    widths
}

fn numeric(text: &str) -> Option<Value> {
    let text = text.trim();
    if let Ok(number) = text.parse::<i64>() {
        return Some(Value::Int(number));
    }

    text.parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
        .map(Value::Float)
}

/// Layers the rows style, the column style and the cell style; `None` when none is set.
fn layered(base: Option<&Style>, column: Option<&Style>, cell: Option<&Style>) -> Option<Style> {
    let mut styles = [base, column, cell].into_iter().flatten();
    let first = styles.next()?;

    Some(styles.fold(first.clone(), |merged, style| merged.merge(style)))
}

/// Every column becomes a row, with the column name first when headers are on.
fn transposed(rows: Vec<Row>, with_header: bool) -> Vec<Row> {
    let columns = rows.iter().map(Row::len).max().unwrap_or(0);
    let names: Vec<String> = rows
        .iter()
        .find(|row| !row.is_positional())
        .map(|row| row.keys().to_vec())
        .unwrap_or_default();

    (0..columns)
        .map(|column| {
            let mut cells = Vec::with_capacity(rows.len() + 1);
            if with_header && let Some(name) = names.get(column) {
                cells.push(crate::row::Cell::new(name.as_str()));
            }
            for row in &rows {
                cells.push(row.cells().get(column).cloned().unwrap_or_default());
            }

            Row::list(cells)
        })
        .collect()
}

fn font_scale(style: Option<&Style>) -> f64 {
    const DEFAULT_FONT_SIZE: f64 = 11.0;
    let mut scale = 1.0;
    if let Some(style) = style {
        if style.bold == Some(true) {
            scale *= 1.08;
        }
        if let Some(size) = style.font_size.filter(|size| *size > 0.0) {
            scale *= size / DEFAULT_FONT_SIZE;
        }
    }

    scale
}

fn display_length(value: &CellValue) -> f64 {
    match value {
        CellValue::Empty => 0.0,
        CellValue::Bool(true) => 4.0,
        CellValue::Bool(false) => 5.0,
        CellValue::Int(number) => number.to_string().len() as f64,
        CellValue::Float(number) => number.to_string().len() as f64,
        CellValue::DateTime(value) => {
            if value.is_date() {
                10.0
            } else {
                19.0
            }
        }
        CellValue::Formula(formula) => (formula.chars().count() + 1) as f64,
        CellValue::Text(text) => text.lines().map(|line| line.chars().count()).max().unwrap_or(0) as f64,
    }
}
