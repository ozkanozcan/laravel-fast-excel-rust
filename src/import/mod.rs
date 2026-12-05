//! The import pipeline: opening a file in any format, then applying the import options to its raw rows.

mod csv;
mod ods;
mod xlsx;

use std::collections::HashSet;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread::JoinHandle;

use crate::error::{Error, Result};
use crate::format::Format;
use crate::options::{Options, SheetSelector};
use crate::row::{Cell, Row};
use crate::sheet::{ImportedSheet, ImportedSheets};
use crate::value::Value;

/// A reader that can seek, what xlsx and ods need.
pub trait ReadSeek: Read + Seek + Send {}

impl<T: Read + Seek + Send> ReadSeek for T {}

/// Where the bytes of an import come from.
pub(crate) enum Source<'a> {
    Path(PathBuf),
    Seekable(Box<dyn ReadSeek + 'a>),
    /// A reader without `Seek`, usable for csv only.
    Stream(Box<dyn Read + Send + 'a>),
}

/// The raw rows of one file. A row is its cells from column 1; the row number is 1-based.
pub(crate) trait Book {
    fn sheet_names(&mut self) -> Result<Vec<String>>;
    /// Calls `visit` with the 1-based row number and the cells of every non-skipped row of the sheet (0-based
    /// position) until it returns `false`.
    fn scan(&mut self, sheet: usize, visit: &mut dyn FnMut(usize, Vec<Value>) -> Result<bool>) -> Result<()>;
}

pub(crate) fn open<'a>(options: &Options, source: Source<'a>, format: Option<Format>) -> Result<Box<dyn Book + 'a>> {
    match source {
        Source::Stream(reader) => match format {
            None | Some(Format::Csv) => Ok(Box::new(csv::CsvBook::new(&options.csv, reader)?)),
            Some(other) => Err(Error::Unsupported(format!("reading {other} needs a seekable reader"))),
        },
        Source::Path(path) => {
            let mut file = File::open(&path)?;
            let format = match format.or_else(|| Format::from_path(&path)) {
                Some(format) => format,
                None => sniff(&mut file)?,
            };

            open_seekable(options, Box::new(BufReader::new(file)), format)
        }
        Source::Seekable(mut reader) => {
            let format = match format {
                Some(format) => format,
                None => sniff(&mut reader)?,
            };

            open_seekable(options, reader, format)
        }
    }
}

fn open_seekable<'a>(options: &Options, reader: Box<dyn ReadSeek + 'a>, format: Format) -> Result<Box<dyn Book + 'a>> {
    Ok(match format {
        Format::Xlsx => Box::new(xlsx::XlsxBook::new(reader)?),
        Format::Ods => Box::new(ods::OdsBook::new(reader)?),
        Format::Csv => Box::new(csv::CsvBook::new(&options.csv, reader)?),
    })
}

fn sniff(reader: &mut (impl Read + Seek + ?Sized)) -> Result<Format> {
    let mut head = Vec::with_capacity(256);
    (&mut *reader).take(256).read_to_end(&mut head)?;
    reader.seek(SeekFrom::Start(0))?;

    Ok(Format::sniff(&head))
}

/// The 0-based position of the sheet the options select.
pub(crate) fn selected_sheet(options: &Options, names: &[String]) -> Result<usize> {
    let position = match &options.sheet {
        SheetSelector::Position(position) => position.checked_sub(1).filter(|index| *index < names.len()),
        SheetSelector::Name(name) => names.iter().position(|candidate| candidate == name),
    };

    position.ok_or_else(|| Error::SheetNotFound(options.sheet.to_string()))
}

/// Reads the rows of the selected sheet and hands them to `emit` until it returns `false`.
pub(crate) fn read_selected(
    options: &Options,
    book: &mut dyn Book,
    emit: &mut dyn FnMut(Row) -> Result<bool>,
) -> Result<()> {
    let names = book.sheet_names()?;
    let sheet = selected_sheet(options, &names)?;

    read_sheet(options, book, sheet, emit)
}

pub(crate) fn read_all(options: &Options, book: &mut dyn Book) -> Result<ImportedSheets> {
    let names = book.sheet_names()?;
    let mut sheets = Vec::with_capacity(names.len());
    for (index, name) in names.into_iter().enumerate() {
        let mut rows = Vec::new();
        read_sheet(options, book, index, &mut |row| {
            rows.push(row);
            Ok(true)
        })?;
        sheets.push(ImportedSheet { name, rows });
    }

    Ok(ImportedSheets::new(sheets))
}

/// Applies start row, header row, limits, column filters and header normalization to the sheet's raw rows.
pub(crate) fn read_sheet(
    options: &Options,
    book: &mut dyn Book,
    sheet: usize,
    emit: &mut dyn FnMut(Row) -> Result<bool>,
) -> Result<()> {
    if options.transpose {
        let mut rows = Vec::new();
        stream_sheet(options, book, sheet, &mut |row| {
            rows.push(row);
            Ok(true)
        })?;
        for row in pivot(&rows, options.with_header) {
            if !emit(row)? {
                break;
            }
        }

        return Ok(());
    }

    stream_sheet(options, book, sheet, emit)
}

fn stream_sheet(
    options: &Options,
    book: &mut dyn Book,
    sheet: usize,
    emit: &mut dyn FnMut(Row) -> Result<bool>,
) -> Result<()> {
    let header_index = options.header_row_index();
    let first_data = options.first_data_row();
    let mut headers: Option<Arc<Vec<String>>> = None;
    let mut count = 0usize;

    book.scan(sheet, &mut |index, raw| {
        let mut cells = pick(options, raw);
        if cells.iter().all(Value::is_empty) {
            return Ok(true);
        }
        if options.with_header && index == header_index {
            headers = Some(Arc::new(unique_headers(options, &cells)));

            return Ok(true);
        }
        if index < first_data {
            return Ok(true);
        }
        if let (true, Some(headers)) = (options.with_header, headers.as_ref()) {
            cells.resize(headers.len(), Value::Null);
        }
        let row_keys = if options.with_header { headers.clone() } else { None };
        count += 1;
        let keep_going = emit(Row::from_parts(row_keys, cells.into_iter().map(Cell::new).collect()))?;

        Ok(keep_going && options.limit_rows.is_none_or(|limit| count < limit))
    })
}

/// Applies `only_columns` or `limit_columns` to the raw cells.
fn pick(options: &Options, raw: Vec<Value>) -> Vec<Value> {
    if let Some(columns) = &options.only_columns {
        return columns
            .iter()
            .map(|column| raw.get(column - 1).cloned().unwrap_or(Value::Null))
            .collect();
    }
    let mut raw = raw;
    if let Some(end) = options.end_column {
        raw.truncate(end);
    }

    raw
}

/// An empty header becomes `column_N` (N is the sheet column) and a repeated one gets a numeric suffix:
/// `Name`, `Name_2`.
fn unique_headers(options: &Options, cells: &[Value]) -> Vec<String> {
    let mut used: HashSet<String> = HashSet::with_capacity(cells.len());

    cells
        .iter()
        .enumerate()
        .map(|(index, cell)| {
            let mut header = cell.to_text().into_owned();
            if header.is_empty() {
                let column = options
                    .only_columns
                    .as_ref()
                    .and_then(|columns| columns.get(index).copied())
                    .unwrap_or(index + 1);
                header = format!("column_{column}");
            }
            let base = header.clone();
            let mut suffix = 1;
            while used.contains(&header) {
                suffix += 1;
                header = format!("{base}_{suffix}");
            }
            used.insert(header.clone());

            header
        })
        .collect()
}

/// Every column becomes a row whose first cell is the column name.
fn pivot(rows: &[Row], with_header: bool) -> Vec<Row> {
    let columns = rows.iter().map(Row::len).max().unwrap_or(0);
    let names = rows
        .iter()
        .find(|row| !row.is_positional())
        .map(|row| row.keys().to_vec())
        .unwrap_or_default();

    (0..columns)
        .map(|column| {
            let mut cells: Vec<Cell> = Vec::with_capacity(rows.len() + 1);
            if with_header && let Some(name) = names.get(column) {
                cells.push(Cell::new(name.as_str()));
            }
            for row in rows {
                cells.push(Cell::new(row.at(column).cloned().unwrap_or(Value::Null)));
            }

            Row::from_parts(None, cells)
        })
        .collect()
}

/// Rows read one at a time from a file on a background thread, see
/// [`FastExcel::import_lazy`](crate::FastExcel::import_lazy).
///
/// The reader thread stays at most a few hundred rows ahead, so memory use does not grow with the file. Dropping the
/// iterator stops the thread. An error ends the iteration and is its last item.
#[derive(Debug)]
pub struct LazyRows {
    receiver: Option<Receiver<Result<Row>>>,
    handle: Option<JoinHandle<()>>,
}

impl LazyRows {
    const BUFFERED_ROWS: usize = 256;

    pub(crate) fn spawn(options: Options, source: Source<'static>, format: Option<Format>) -> Self {
        let (sender, receiver) = mpsc::sync_channel(Self::BUFFERED_ROWS);
        let handle = std::thread::spawn(move || {
            let result = (|| {
                options.check()?;
                let mut book = open(&options, source, format)?;

                read_selected(&options, book.as_mut(), &mut |row| Ok(sender.send(Ok(row)).is_ok()))
            })();
            if let Err(error) = result {
                let _ = sender.send(Err(error));
            }
        });

        Self {
            receiver: Some(receiver),
            handle: Some(handle),
        }
    }
}

impl Iterator for LazyRows {
    type Item = Result<Row>;

    fn next(&mut self) -> Option<Self::Item> {
        self.receiver.as_ref()?.recv().ok()
    }
}

impl Drop for LazyRows {
    fn drop(&mut self) {
        // Closing the channel makes the reader thread's next send fail, which ends it.
        self.receiver = None;
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
