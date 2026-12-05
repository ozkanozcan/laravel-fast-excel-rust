use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufWriter, Cursor, Write};
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::export::{Exporter, SeekWrite};
use crate::format::{CsvConfig, Format, ValueFormat};
use crate::import::{self, LazyRows};
use crate::input::Input;
use crate::options::{AutoSize, ColumnRef, Options, SheetSelector};
use crate::row::Row;
use crate::sheet::{ImportedSheets, IntoSheets, Sheet};
use crate::style::Style;

/// Fast import and export of spreadsheets: xlsx, csv and ods, with the fluent API of
/// [rap2hpoutre/fast-excel](https://github.com/rap2hpoutre/fast-excel).
///
/// ```
/// use laravel_fastexcel::{FastExcel, Format, row};
///
/// # fn main() -> laravel_fastexcel::Result<()> {
/// let users = vec![
///     row! { "id" => 1, "name" => "Jane" },
///     row! { "id" => 2, "name" => "John" },
/// ];
///
/// // Export to any format, here into memory.
/// let xlsx = FastExcel::new().data(users).export_to_vec(Format::Xlsx)?;
///
/// // Import reads the first sheet and keys every row by the header row.
/// let rows = FastExcel::new().import(laravel_fastexcel::Input::bytes(xlsx))?;
/// assert_eq!(rows[1].string("name"), "John");
/// # Ok(())
/// # }
/// ```
///
/// Option methods consume and return the value so they chain. An invalid option (a bad column reference, an unknown
/// csv charset) is remembered and returned by the next import or export.
#[derive(Debug, Default)]
pub struct FastExcel {
    options: Options,
    data: Vec<Sheet>,
}

impl FastExcel {
    /// A `FastExcel` with the defaults: header row on, first sheet, start at row 1, no limits, csv with comma, double
    /// quote and a UTF-8 byte order mark.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A `FastExcel` that starts from a copy of the settings of another one, without its data.
    #[must_use]
    pub fn from_options(options: Options) -> Self {
        Self {
            options,
            data: Vec::new(),
        }
    }

    /// A copy of the settings, to configure other instances from ([`FastExcel::from_options`]).
    #[must_use]
    pub fn options(&self) -> Options {
        self.options.clone()
    }

    /// Sets the data to export: a collection or iterator of rows ([`IntoRow`](crate::IntoRow)), a [`Sheet`] or a
    /// [`SheetCollection`](crate::SheetCollection). The Facade's `FastExcel::data($list)` and the constructor of
    /// `new FastExcel($list)`.
    #[must_use]
    pub fn data(mut self, data: impl IntoSheets) -> Self {
        self.data = data.into_sheets();
        self
    }

    /// The first invalid option, if any.
    ///
    /// # Errors
    ///
    /// The error that import and export would return.
    pub fn check(&self) -> Result<()> {
        self.options.check()
    }

    // ---- shared options ----

    /// Sets the csv dialect for reading and writing (`configureCsv`). The charset is a label such as `UTF-8`,
    /// `ISO-8859-9`, `windows-1254` or `gbk`; `bom` writes a UTF-8 byte order mark. UTF-16 can be read, not written.
    #[must_use]
    pub fn configure_csv(self, delimiter: char, enclosure: char, encoding: &str, bom: bool) -> Self {
        self.csv(CsvConfig {
            delimiter,
            enclosure,
            encoding: encoding.to_owned(),
            bom,
        })
    }

    /// Sets the csv dialect from a [`CsvConfig`].
    #[must_use]
    pub fn csv(mut self, config: CsvConfig) -> Self {
        match config.validate() {
            Ok(_) => self.options.csv = config,
            Err(error) => self.options.fail(error),
        }
        self
    }

    /// Reads rows without a header row (`withoutHeaders`): every row is positional. On export no header row is
    /// written.
    #[must_use]
    pub fn without_headers(mut self) -> Self {
        self.options.with_header = false;
        self
    }

    /// Swaps rows and columns (`transpose`). On import every column becomes a positional row whose first cell is the
    /// column name; on export every source column becomes a row, with its name first, and no header row is written. It
    /// buffers the whole sheet and cannot be combined with [`FastExcel::import_lazy`].
    #[must_use]
    pub fn transpose(mut self) -> Self {
        self.options.transpose = true;
        self
    }

    // ---- import options ----

    /// The sheet to import, by 1-based position or by name (`sheet`).
    #[must_use]
    pub fn sheet(mut self, sheet: impl Into<SheetSelector>) -> Self {
        let sheet = sheet.into();
        if sheet == SheetSelector::Position(0) {
            self.options
                .fail(Error::InvalidOption("sheet positions start at 1".to_owned()));
        } else {
            self.options.sheet = sheet;
        }
        self
    }

    /// The 1-based row where reading starts (`startRow`). Without [`FastExcel::header_row`] that row is also the
    /// header row.
    #[must_use]
    pub fn start_row(mut self, row: usize) -> Self {
        if row == 0 {
            self.options
                .fail(Error::InvalidOption("start row must be 1 or more".to_owned()));
        } else {
            self.options.start_row = row;
        }
        self
    }

    /// Reads the header from this 1-based row while the data starts at [`FastExcel::start_row`] (`headerRow`), which
    /// makes chunked imports possible: `header_row(1).start_row(155).limit_rows(100)`.
    #[must_use]
    pub fn header_row(mut self, row: usize) -> Self {
        if row == 0 {
            self.options
                .fail(Error::InvalidOption("header row must be 1 or more".to_owned()));
        } else {
            self.options.header_row = Some(row);
        }
        self
    }

    /// Imports at most this many data rows, the header excluded (`limitRows`).
    #[must_use]
    pub fn limit_rows(mut self, rows: usize) -> Self {
        self.options.limit_rows = Some(rows);
        self
    }

    /// Stops each imported row after this column, given as a letter reference or a count: `"H"` and `8` are the same
    /// (`limitColumns`). Replaces [`FastExcel::only_columns`].
    #[must_use]
    pub fn limit_columns(mut self, column: impl Into<ColumnRef>) -> Self {
        match column.into().index() {
            Ok(index) => {
                self.options.end_column = Some(index);
                self.options.only_columns = None;
            }
            Err(error) => self.options.fail(error),
        }
        self
    }

    /// Keeps only these columns when importing, as letters or 1-based numbers, in the order given (`onlyColumns`).
    /// Replaces [`FastExcel::limit_columns`].
    #[must_use]
    pub fn only_columns<I>(mut self, columns: I) -> Self
    where
        I: IntoIterator,
        I::Item: Into<ColumnRef>,
    {
        let mut indexes = Vec::new();
        for column in columns {
            match column.into().index() {
                Ok(index) if indexes.contains(&index) => {
                    self.options
                        .fail(Error::InvalidColumn(format!("column {index} is listed twice")));
                    return self;
                }
                Ok(index) => indexes.push(index),
                Err(error) => {
                    self.options.fail(error);
                    return self;
                }
            }
        }
        self.options.end_column = None;
        self.options.only_columns = (!indexes.is_empty()).then_some(indexes);
        self
    }

    // ---- export options ----

    /// Styles the header row (`headerStyle`).
    #[must_use]
    pub fn header_style(mut self, style: Style) -> Self {
        self.options.header_style = Some(style);
        self
    }

    /// Styles every data row (`rowsStyle`).
    #[must_use]
    pub fn rows_style(mut self, style: Style) -> Self {
        self.options.rows_style = Some(style);
        self
    }

    /// Styles single header cells by 0-based column position (`setHeaderColumnStyles`).
    #[must_use]
    pub fn set_header_column_styles(mut self, styles: impl IntoIterator<Item = (usize, Style)>) -> Self {
        self.options.header_column_styles = styles.into_iter().collect::<BTreeMap<_, _>>();
        self
    }

    /// Styles the data cells of columns by 0-based column position (`setColumnStyles`).
    #[must_use]
    pub fn set_column_styles(mut self, styles: impl IntoIterator<Item = (usize, Style)>) -> Self {
        self.options.column_styles = styles.into_iter().collect::<BTreeMap<_, _>>();
        self
    }

    /// Writes every number as a text cell (`stringValues`), which keeps leading zeros and long numeric ids such as
    /// phone numbers. [`FastExcel::set_column_format`] wins over it.
    #[must_use]
    pub fn string_values(mut self) -> Self {
        self.options.string_values = true;
        self
    }

    /// Forces the cell type of named columns (`setColumnFormat`): `ValueFormat::String` or `ValueFormat::Number`.
    #[must_use]
    pub fn set_column_format<I, K>(mut self, formats: I) -> Self
    where
        I: IntoIterator<Item = (K, ValueFormat)>,
        K: Into<String>,
    {
        self.options.column_formats = formats
            .into_iter()
            .map(|(name, format)| (name.into(), format))
            .collect();
        self
    }

    /// Writes text that starts with `=` as text (`escapeFormulas`). Without it such text becomes a live formula, as
    /// in the PHP package; turn this on when exporting user supplied text.
    #[must_use]
    pub fn escape_formulas(mut self) -> Self {
        self.options.escape_formulas = true;
        self
    }

    /// Leaves columns whose name starts with `_` out of the file, header and rows (`hideColumnsPrefixedWith()`).
    #[must_use]
    pub fn hide_columns(self) -> Self {
        self.hide_columns_prefixed_with("_")
    }

    /// Leaves columns whose name starts with the prefix out of the file (`hideColumnsPrefixedWith`). Only keyed rows
    /// have names to match.
    #[must_use]
    pub fn hide_columns_prefixed_with(mut self, prefix: impl Into<String>) -> Self {
        let prefix = prefix.into();
        if prefix.is_empty() {
            self.options.fail(Error::InvalidOption(
                "the prefix of hidden columns must not be empty".to_owned(),
            ));
        } else {
            self.options.hide_prefix = Some(prefix);
        }
        self
    }

    /// Sizes every xlsx column to its widest value, at most 60 characters (`autoSizeColumns`). Column widths are
    /// measured while rows stream by and written when the sheet ends, so nothing is buffered.
    #[must_use]
    pub fn auto_size_columns(self) -> Self {
        self.auto_size_columns_with(true, 60.0, 0.0)
    }

    /// [`FastExcel::auto_size_columns`] with a switch and the bounds in characters: `auto_size_columns_with(true,
    /// 30.0, 12.0)` never gives a column more than 30 or less than 12.
    ///
    /// This is an estimate from the number of characters (adjusted for bold and font size), not Excel's AutoFit.
    #[must_use]
    pub fn auto_size_columns_with(mut self, enabled: bool, max_width: f64, min_width: f64) -> Self {
        if !(0.0..=255.0).contains(&max_width) || !(0.0..=max_width).contains(&min_width) {
            self.options.fail(Error::InvalidOption(
                "auto size widths must satisfy 0 <= min <= max <= 255".to_owned(),
            ));
        } else {
            self.options.auto_size = enabled.then_some(AutoSize {
                max: max_width,
                min: min_width,
            });
        }
        self
    }

    /// Sets the width of a column in characters (xlsx and ods), the 1-based equivalent of
    /// `$options->setColumnWidth($width, $column)`.
    #[must_use]
    pub fn set_column_width(self, width: f64, column: impl Into<ColumnRef>) -> Self {
        let column = column.into();
        self.set_column_width_for_range(width, column.clone(), column)
    }

    /// Sets the width of a range of columns, `setColumnWidthForRange`.
    #[must_use]
    pub fn set_column_width_for_range(
        mut self,
        width: f64,
        first: impl Into<ColumnRef>,
        last: impl Into<ColumnRef>,
    ) -> Self {
        match (first.into().index(), last.into().index()) {
            (Ok(first), Ok(last)) if first <= last && (0.0..=255.0).contains(&width) => {
                self.options.column_widths.push((first, last, width));
            }
            (Err(error), _) | (_, Err(error)) => self.options.fail(error),
            _ => self.options.fail(Error::InvalidOption(
                "a column range needs first <= last and a width from 0 to 255".to_owned(),
            )),
        }
        self
    }

    /// Makes xlsx sheets right to left, for Arabic or Hebrew.
    #[must_use]
    pub fn right_to_left(mut self) -> Self {
        self.options.right_to_left = true;
        self
    }

    // ---- export ----

    /// Writes the data to a file and returns its absolute path (`export`). The format comes from the name like in the
    /// PHP package: a name ending in `csv` or `ods` is that format, anything else is xlsx. A partly written file is
    /// removed when the export fails.
    ///
    /// # Errors
    ///
    /// Invalid options, a csv with several sheets, an I/O error, an error from a row source, or whatever the format
    /// rejects (xlsx: sheet names, the limit of 1,048,576 rows).
    pub fn export(self, path: impl AsRef<Path>) -> Result<PathBuf> {
        let path = path.as_ref();
        let format = Format::for_export(path);
        self.validate(format)?;
        let mut writer = BufWriter::new(File::create(path)?);
        // The writer is lent, not handed over, so a failing final flush is reported instead of lost in a drop.
        let result = self.write(format, &mut writer).and_then(|()| Ok(writer.flush()?));
        if let Err(error) = result {
            let _ = std::fs::remove_file(path);

            return Err(error);
        }

        Ok(std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()))
    }

    /// Writes the data to a writer in the given format.
    ///
    /// # Errors
    ///
    /// As [`FastExcel::export`]. The writer may already hold part of the file when an error occurs.
    pub fn export_to(self, format: Format, writer: impl SeekWrite) -> Result<()> {
        self.validate(format)?;

        self.write(format, writer)
    }

    /// Writes the data into memory.
    ///
    /// # Errors
    ///
    /// As [`FastExcel::export`].
    pub fn export_to_vec(self, format: Format) -> Result<Vec<u8>> {
        let mut buffer = Cursor::new(Vec::new());
        self.export_to(format, &mut buffer)?;

        Ok(buffer.into_inner())
    }

    /// Writes the data as csv to a writer that cannot seek, such as a network stream or a channel. Rows are written
    /// as they are read from the data.
    ///
    /// # Errors
    ///
    /// As [`FastExcel::export`].
    pub fn export_csv_to(self, writer: impl Write + Send) -> Result<()> {
        self.validate(Format::Csv)?;
        let mut exporter = Exporter::new_csv(self.options, writer)?;
        pump(&mut exporter, self.data)?;

        exporter.finish()
    }

    /// A push writer for rows that arrive one by one, for example from an async database cursor. The data set with
    /// [`FastExcel::data`] is not used.
    ///
    /// # Errors
    ///
    /// Invalid options, or a csv charset that cannot be written.
    pub fn exporter<'w>(&self, format: Format, writer: impl SeekWrite + 'w) -> Result<Exporter<'w>> {
        Exporter::new(self.options.clone(), format, writer)
    }

    /// A push writer for csv into a writer that cannot seek.
    ///
    /// # Errors
    ///
    /// As [`FastExcel::exporter`].
    pub fn csv_exporter<'w>(&self, writer: impl Write + Send + 'w) -> Result<Exporter<'w>> {
        Exporter::new_csv(self.options.clone(), writer)
    }

    fn validate(&self, format: Format) -> Result<()> {
        self.options.check()?;
        if format == Format::Csv && self.data.len() > 1 {
            return Err(Error::MultipleSheets(format));
        }

        Ok(())
    }

    fn write(self, format: Format, writer: impl SeekWrite) -> Result<()> {
        let mut exporter = Exporter::new(self.options, format, writer)?;
        pump(&mut exporter, self.data)?;

        exporter.finish()
    }

    // ---- import ----

    /// Reads the selected sheet (the first by default) into rows (`import`).
    ///
    /// The header row names the columns of every row; an empty header becomes `column_N` and a repeated one gets a
    /// suffix (`Name`, `Name_2`). Rows with fewer cells than headers are padded with `Null`, rows with more are cut.
    /// Fully empty rows are skipped but still count for row numbers.
    ///
    /// # Errors
    ///
    /// Invalid options, a missing file or sheet, or a file that cannot be parsed.
    pub fn import<'a>(&self, input: impl Into<Input<'a>>) -> Result<Vec<Row>> {
        let mut rows = Vec::new();
        self.each_row(input, |row| {
            rows.push(row);
            Ok(true)
        })?;

        Ok(rows)
    }

    /// Reads rows and passes each to a callback; what the callback returns is collected, `None` is skipped
    /// (`import($path, $callback)`). Return `None` to process rows without keeping them in memory.
    ///
    /// ```no_run
    /// use laravel_fastexcel::FastExcel;
    ///
    /// # fn main() -> laravel_fastexcel::Result<()> {
    /// let names = FastExcel::new().import_map("users.xlsx", |row| Some(row.string("Name")))?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// As [`FastExcel::import`].
    pub fn import_map<'a, T>(
        &self,
        input: impl Into<Input<'a>>,
        mut callback: impl FnMut(Row) -> Option<T>,
    ) -> Result<Vec<T>> {
        self.import_with(input, |row| Ok::<_, std::convert::Infallible>(callback(row)))
    }

    /// [`FastExcel::import_map`] for a callback that can fail, such as one that inserts into a database. The first
    /// error stops the import and is returned as [`Error::Callback`].
    ///
    /// # Errors
    ///
    /// As [`FastExcel::import`], or the callback's error.
    pub fn import_with<'a, T, E>(
        &self,
        input: impl Into<Input<'a>>,
        mut callback: impl FnMut(Row) -> Result<Option<T>, E>,
    ) -> Result<Vec<T>>
    where
        E: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        let mut collected = Vec::new();
        self.each_row(input, |row| {
            if let Some(item) = callback(row).map_err(Error::callback)? {
                collected.push(item);
            }

            Ok(true)
        })?;

        Ok(collected)
    }

    /// Reads every sheet, each with its name (`importSheets`, `withSheetsNames`). A csv has one sheet, `Sheet1`.
    /// `sheet()` is ignored.
    ///
    /// # Errors
    ///
    /// As [`FastExcel::import`].
    pub fn import_sheets<'a>(&self, input: impl Into<Input<'a>>) -> Result<ImportedSheets> {
        self.options.check()?;
        let input = input.into();
        let mut book = import::open(&self.options, input.source, input.format)?;

        import::read_all(&self.options, book.as_mut())
    }

    /// [`FastExcel::import_sheets`] with a callback that receives the sheet name and the row
    /// (`withSheetContext()->importSheets($path, fn ($sheetName, $row) => ...)`). What it returns is collected,
    /// `None` skips the row.
    ///
    /// # Errors
    ///
    /// As [`FastExcel::import_with`].
    pub fn import_sheets_with<'a, T, E>(
        &self,
        input: impl Into<Input<'a>>,
        mut callback: impl FnMut(&str, Row) -> Result<Option<T>, E>,
    ) -> Result<Vec<T>>
    where
        E: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        self.options.check()?;
        let input = input.into();
        let mut book = import::open(&self.options, input.source, input.format)?;
        let names = book.sheet_names()?;
        let mut collected = Vec::new();
        for (index, name) in names.iter().enumerate() {
            import::read_sheet(&self.options, book.as_mut(), index, &mut |row| {
                if let Some(item) = callback(name, row).map_err(Error::callback)? {
                    collected.push(item);
                }

                Ok(true)
            })?;
        }

        Ok(collected)
    }

    /// Reads the selected sheet row by row on a background thread and yields the rows as an iterator
    /// (`importLazy`), so a large file is never held in memory as rows. xlsx and csv are streamed; ods loads one
    /// sheet at a time. Dropping the iterator stops the reading.
    ///
    /// ```no_run
    /// use laravel_fastexcel::FastExcel;
    ///
    /// # fn main() -> laravel_fastexcel::Result<()> {
    /// for row in FastExcel::new().import_lazy("users.xlsx") {
    ///     let row = row?;
    ///     println!("{}", row.string("Email"));
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// Errors are the last item of the iterator. `transpose()` is not supported and is reported as an error.
    #[must_use]
    pub fn import_lazy(&self, input: impl Into<Input<'static>>) -> LazyRows {
        let input = input.into();
        let mut options = self.options.clone();
        if options.transpose {
            options.fail(Error::Unsupported(
                "transpose() cannot be combined with a lazy import".to_owned(),
            ));
        }

        LazyRows::spawn(options, input.source, input.format)
    }

    fn each_row<'a>(&self, input: impl Into<Input<'a>>, mut visit: impl FnMut(Row) -> Result<bool>) -> Result<()> {
        self.options.check()?;
        let input = input.into();
        let mut book = import::open(&self.options, input.source, input.format)?;

        import::read_selected(&self.options, book.as_mut(), &mut visit)
    }
}

fn pump(exporter: &mut Exporter<'_>, sheets: Vec<Sheet>) -> Result<()> {
    for sheet in sheets {
        exporter.start_sheet(sheet.name.unwrap_or_default())?;
        for row in sheet.rows {
            exporter.write_row(row?)?;
        }
    }

    Ok(())
}

/// The global helper: a new [`FastExcel`], the counterpart of the PHP `fastexcel()` function.
///
/// ```
/// use laravel_fastexcel::{fastexcel, row};
///
/// let xlsx = fastexcel().data(vec![row! { "id" => 1 }]).export_to_vec(laravel_fastexcel::Format::Xlsx);
/// assert!(xlsx.is_ok());
/// ```
#[must_use]
pub fn fastexcel() -> FastExcel {
    FastExcel::new()
}
