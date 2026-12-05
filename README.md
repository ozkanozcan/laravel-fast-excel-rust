# laravel-fastexcel

> Part of **OzSuite**, open-source packages for Laravel Rust by Özkan Özcan. A community package, not an official Laravel package. See [all OzSuite packages](https://github.com/ozkanozcan/laravel-rust-packages).

The Laravel Rust counterpart of [rap2hpoutre/fast-excel](https://github.com/rap2hpoutre/fast-excel) (created by Raphaël
Huchet, MIT licensed): import and export spreadsheets (xlsx, csv and ods) with a small fluent API, streaming rows so
large files do not have to fit in memory. The core works without the framework.

```rust
use laravel_fastexcel::{FastExcel, row};

let users = vec![
    row! { "id" => 1, "name" => "Jane" },
    row! { "id" => 2, "name" => "John" },
];

// Export: the format comes from the name, like in the PHP package.
let path = FastExcel::new().data(users).export("users.xlsx")?;

// Import: the header row names the columns of every row.
for row in FastExcel::new().import("users.xlsx")? {
    println!("{} {}", row.string("id"), row.string("name"));
}
```

> **Beta notice.** Laravel Rust (`laravel-rust` 0.1.x and 0.2.x) is in beta and its API may change before 1.0. All framework
> code in this crate lives in the `integration` module behind the `laravel` feature, so a framework change only
> touches that layer. Reading, writing and every option do not depend on the framework.

## Installation

```shell
cargo add laravel-fastexcel
```

Use only the spreadsheet core, without Laravel Rust:

```shell
cargo add laravel-fastexcel --no-default-features
```

## Export

`FastExcel::new().data(..)` takes anything that iterates rows: a `Vec<Row>`, an iterator, a `Sheet` or a
`SheetCollection`. A row is a `Row`, or anything that implements `IntoRow` (lists of values, lists or maps of name and
value pairs, your own types).

```rust
use laravel_fastexcel::{FastExcel, Row, Sheet, row};

// xlsx, csv and ods: the name decides, anything else is xlsx.
FastExcel::new().data(rows).export("invoices.csv")?;

// export() returns the absolute path of the written file. To memory or any writer:
let bytes = FastExcel::new().data(rows).export_to_vec(laravel_fastexcel::Format::Ods)?;

// Only some attributes, with column names: a callback maps each item, and returns None to skip it.
let sheet = Sheet::map(users, |user| {
    user.active.then(|| row! {
        "Email" => user.email,
        "First Name" => user.firstname,
        "Last Name" => user.lastname.to_uppercase(),
    })
});
FastExcel::new().data(sheet).export("users.csv")?;
```

Your own types become rows by implementing `IntoRow`, or with the `serde` feature through `Sheet::from_serialize` (a
struct becomes one column per field, in declaration order):

```rust
impl IntoRow for User {
    fn into_row(self) -> Row {
        Row::new().with("Name", self.name).with("Email", self.email)
    }
}

FastExcel::new().data(users).export("users.xlsx")?;                                  // IntoRow
FastExcel::new().data(Sheet::from_serialize(users)).export("users.xlsx")?;           // Serialize
```

Values are `Value`s: `Null`, `Bool`, `Int`, `Float`, `String`, `DateTime` and (export only) `Formula`. Numbers,
booleans, strings, `Option`s of them and the `jiff` date types convert with `.into()`. A cell can carry its own style:
`Cell::styled("paid", Style::new().font_bold())`.

### Hidden columns

Keep helper values in a row without writing them. Columns whose name starts with the prefix (`_` by default) are left
out of the header and of every row:

```rust
FastExcel::new().hide_columns().data(rows).export("users.csv")?;              // prefix "_"
FastExcel::new().hide_columns_prefixed_with("tmp_").data(rows).export("users.csv")?;
```

### Value types

By default numbers are numbers and text is text. `string_values()` writes every number as a text cell (leading zeros,
long ids, phone numbers), and `set_column_format` overrides it per column and wins:

```rust
use laravel_fastexcel::ValueFormat;

FastExcel::new()
    .string_values()
    .set_column_format([("id", ValueFormat::Number), ("phone", ValueFormat::String)])
    .data(rows)
    .export("users.xlsx")?;
```

### Formulas

Text that starts with `=` becomes a live formula in xlsx and ods, as in the PHP package. `escape_formulas()` writes it
as text instead (use it for user supplied text). `Cell::formula("SUM(A2:A9)")` and `Value::formula(..)` are formulas
that stay formulas.

### Styles

The names are those of OpenSpout's `Style`, in snake case. Styles apply to xlsx.

```rust
use laravel_fastexcel::{Color, Style};

FastExcel::new()
    .header_style(Style::new().font_bold())
    .rows_style(Style::new().font_size(15.0).wrap_text().background_color("EDEDED".parse()?))
    .set_header_column_styles([(0, Style::new().background_color(Color::YELLOW)), (1, Style::new().font_color(Color::BLUE))])
    .set_column_styles([(2, Style::new().format("0.00"))])
    .data(rows)
    .export("report.xlsx")?;
```

`Style` has `font_bold`, `font_italic`, `font_underline`, `font_strikethrough`, `font_name`, `font_size`, `font_color`,
`background_color`, `wrap_text`, `shrink_to_fit`, `cell_alignment`, `cell_vertical_alignment`, `border` and `format`.
Layers merge property by property: the rows style, then the column style, then the style of the cell itself.

### Column widths

```rust
FastExcel::new()
    .set_column_width(40.0, 1)                       // first column
    .set_column_width_for_range(15.0, "B", "D")      // columns B to D
    .auto_size_columns()                              // the rest, from the content
    .data(rows)
    .export("report.xlsx")?;
```

`set_column_width` works for xlsx and ods and takes a number or a letter reference. `auto_size_columns()` is xlsx only:
widths are measured while rows stream by and written when the sheet ends, so nothing is buffered. It is an estimate from
the character count (adjusted for bold and font size), not Excel's AutoFit, capped at 60 characters; use
`auto_size_columns_with(true, max, min)` for other bounds.

### Several sheets

```rust
use laravel_fastexcel::SheetCollection;

let sheets = SheetCollection::new()
    .sheet("Users", users)
    .sheet("Second sheet", projects);

FastExcel::new().data(sheets).export("file.xlsx")?;
```

Unnamed sheets are `Sheet1`, `Sheet2`, and so on. csv has no sheets and takes exactly one. Sheet names are checked by
the format (xlsx: at most 31 characters, none of `[ ] : * ? / \`, unique ignoring case).

### Large exports

`export` pulls rows from the data one at a time and writes them as it goes, so an iterator that generates or loads rows
lazily keeps memory flat. xlsx is written in the writer's constant memory mode (rows go to a temporary file in the
system temporary directory, which `TMPDIR` changes); ods is streamed into the archive; csv is written row by row and can
go to a writer that cannot seek with `export_csv_to`.

```rust
let rows = (0..10_000_000).map(|n| row! { "id" => n, "name" => format!("user {n}") });
FastExcel::new().data(Sheet::new(rows)).export("big.xlsx")?;
```

A source that can fail (a database read) is a `Sheet::try_rows(..)` over `Result`s; the first error stops the export and
a partly written file is removed.

Rows that arrive from an async cursor or any source an iterator cannot wrap go through the push writer, which applies
every option too:

```rust
let mut writer = FastExcel::new().exporter(Format::Xlsx, std::fs::File::create("users.xlsx")?)?;
writer.start_sheet("Users")?;
while let Some(user) = cursor.next().await {
    writer.write_row(user?.into_row())?;
}
writer.finish()?;
```

`transpose()` cannot stream: it buffers a sheet to pivot rows and columns.

## Import

`import` reads the first sheet of a file into a `Vec<Row>`. The argument is a path (`&str`, `String`, `Path`, `PathBuf`)
or an `Input`: `Input::bytes(..)`, `Input::reader(..)` or `Input::stream(..)` (csv from a reader that cannot seek).
Without a known suffix the format is sniffed from the content; `Input::format(..)` states it.

```rust
let rows = FastExcel::new().import("file.xlsx")?;

// A csv with a specific delimiter, enclosure and charset (here gbk).
let rows = FastExcel::new().configure_csv(';', '#', "gbk", true).import("file.csv")?;

// Insert while reading: the callback's return value is collected and None is skipped, so
// returning None keeps no rows in memory.
FastExcel::new().import_with("file.xlsx", |row| {
    User::create(&row.string("Name"), &row.string("Email"))?;
    Ok::<_, MyError>(None::<()>)
})?;
```

`import_map` is the same with a callback that cannot fail. Rows carry their header as keys, and `Row` has `get`,
`at`, `string`, `int`, `float` and `bool`. Empty cells are `Value::Null`; xlsx and ods give typed values (numbers,
booleans, `DateTime`), csv gives text.

| Method | PHP | Meaning |
| --- | --- | --- |
| `sheet(2)` / `sheet("Users")` | `sheet()` | Sheet by 1-based position or by name. |
| `without_headers()` | `withoutHeaders()` | Every row is data; rows are positional. |
| `start_row(n)` | `startRow()` | First row to read (1-based). That row is also the header unless `header_row` is set. |
| `header_row(n)` | `headerRow()` | Read the header from row n while data starts at `start_row`. |
| `limit_rows(n)` | `limitRows()` | At most n data rows, the header excluded. |
| `limit_columns("H")` / `limit_columns(8)` | `limitColumns()` | Stop each row after that column. |
| `only_columns(["A", "B", "H"])` | `onlyColumns()` | Keep these columns, letters or numbers, in this order. |
| `transpose()` | `transpose()` | Every column becomes a row whose first cell is its name. |

`limit_columns` and `only_columns` replace each other. Header handling: an empty header becomes `column_N` (N is the
sheet column), a repeated one gets a suffix (`Name`, `Name_2`), a row with fewer cells than headers is padded with
`Null` and a longer one is cut. Fully empty rows are skipped but still count for row numbers.

Chunked imports of a big file:

```rust
let chunk = FastExcel::new()
    .header_row(1)
    .start_row(2 + page * 1000)   // data begins on row 2
    .limit_rows(1000)
    .import("file.xlsx")?;
```

### Several sheets

```rust
let sheets = FastExcel::new().import_sheets("file.xlsx")?;     // every sheet, with its name
let users = sheets.get("Users");

// Skip rows per sheet: the callback gets the sheet name and the row.
let rows = FastExcel::new().import_sheets_with("file.xlsx", |sheet, row| {
    if sheet == "Users" && row.string("email").is_empty() {
        return Ok::<_, std::convert::Infallible>(None);
    }
    Ok(Some(row))
})?;
```

### Large imports

`import_lazy` is `importLazy`: an iterator that reads on a background thread and stays a few hundred rows ahead, so
memory does not grow with the file. xlsx and csv are streamed from the file; for xlsx the workbook's shared strings table
is held in memory, and ods loads one sheet at a time. Dropping the iterator stops the reading.

```rust
for row in FastExcel::new().import_lazy("users.xlsx") {
    let row = row?;      // an error is the last item
    // ...
}
```

`import_with` and `import_map` stream too, on the calling thread.

## CSV

`configure_csv(delimiter, enclosure, encoding, bom)` is `configureCsv` and applies to reading and writing: `';'`, `'#'`,
a charset label (`UTF-8`, `ISO-8859-9`, `windows-1254`, `gbk`, `shift_jis`, any WHATWG label) and whether to write a UTF-8
byte order mark (on by default, so Excel opens the file as UTF-8). A byte order mark is always removed when reading and
takes precedence over the configured charset. UTF-16 can be read but not written. Characters a charset cannot hold are
written as `?`. Fields are enclosed only when they contain the delimiter, the enclosure or a line break. Booleans are
written as `1` and an empty string, what PHP's `fputcsv` writes.

## Laravel Rust

Register the provider to read the `fastexcel` section from `.env` and to get the `FastExcelFactory` singleton:

```rust
Application::configure().with_providers(|providers| {
    providers.add(laravel_fastexcel::FastExcelServiceProvider);
})
```

The provider is optional: `FastExcel::new()` needs no registration. `FastExcel::configured()` is a `FastExcel` with the
section's settings (the defaults when the provider is missing), and `factory.make()` does the same from the container.

| Variable | Default | Meaning |
| --- | --- | --- |
| `FASTEXCEL_CSV_DELIMITER` | `,` | csv field delimiter (one ASCII character). |
| `FASTEXCEL_CSV_ENCLOSURE` | `"` | csv enclosure (one ASCII character). |
| `FASTEXCEL_CSV_ENCODING` | `UTF-8` | csv charset for reading and writing. |
| `FASTEXCEL_CSV_BOM` | `true` | Write a UTF-8 byte order mark. |
| `FASTEXCEL_ESCAPE_FORMULAS` | `false` | Write text starting with `=` as text. |
| `FASTEXCEL_STRING_VALUES` | `false` | Write every number as text. |
| `FASTEXCEL_AUTO_SIZE_COLUMNS` | `false` | Auto size xlsx columns. |
| `FASTEXCEL_AUTO_SIZE_MAX_WIDTH` / `FASTEXCEL_AUTO_SIZE_MIN_WIDTH` | `60` / `0` | Bounds of auto sized columns, in characters. |
| `FASTEXCEL_HIDE_PREFIX` | unset | Leave columns with this prefix out of exports. |
| `FASTEXCEL_RIGHT_TO_LEFT` | `false` | Right to left xlsx sheets. |

`FastExcelConfig::validate()` reports a bad value (an unknown charset, a delimiter that is not ASCII) at boot instead
of at the first export.

### Downloads and uploads

`download` is `download('file.xlsx')`: it exports and returns a `laravel::http::Download` with the right content type and
a safe `Content-Disposition` (non-ASCII names work). The format comes from the name like in `export`.

```rust
async fn export(factory: Inject<FastExcelFactory>) -> laravel::Result<Download> {
    let users = load_users().await?; // Vec<Row>

    Ok(factory.make().data(users).download("users.xlsx")?)
}
```

The file is built in memory before the response starts. For millions of rows export to a file and answer with the
framework's own `File::download(path).delete_after_send()`.

`Input::upload(&uploaded_file)` imports a `laravel::http::UploadedFile`. The format comes from the name the user gave the
file, else from the content:

```rust
#[derive(serde::Deserialize, Validate)]
#[validate(anyone)]
struct ImportUsers {
    #[validate(required)]
    sheet: UploadedFile,
}

async fn import(Valid(form): Valid<ImportUsers>) -> laravel::Result<String> {
    let rows = FastExcel::configured().import(Input::upload(&form.sheet))?;

    Ok(format!("{} rows", rows.len()))
}
```

Complete examples: [`examples/plain.rs`](examples/plain.rs) without the framework and
[`examples/laravel.rs`](examples/laravel.rs).

## Coverage of the PHP package

| PHP | Rust |
| --- | --- |
| `new FastExcel($data)`, `FastExcel::data($data)`, `fastexcel()` | `FastExcel::new().data(..)`, `fastexcel()`, `FastExcel::configured()` |
| `export($path)` to xlsx, csv, ods | `export(path)`, `export_to(format, writer)`, `export_to_vec(format)`, `export_csv_to(writer)` |
| `export($path, $callback)` with `null` or `false` skipping rows | `Sheet::map(items, callback)` returning `None`, `Sheet::try_map` |
| Models, queries, collections, generators, `cursor()` | Collections and iterators of rows, `IntoRow`, `Sheet::from_serialize`, `Sheet::try_rows`, the push `Exporter` |
| `download($name)` | `download(name)` (Laravel integration) |
| `SheetCollection`, sheet names as keys | `SheetCollection::sheet(name, rows)` |
| `import($path)`, `import($path, $callback)` | `import(input)`, `import_map`, `import_with` |
| `importLazy()` | `import_lazy(input)` |
| `importSheets()`, `withSheetsNames()`, `withSheetContext()` | `import_sheets`, `import_sheets_with` (names are always there) |
| `sheet()`, `startRow()`, `headerRow()`, `limitRows()`, `limitColumns()`, `onlyColumns()`, `withoutHeaders()`, `transpose()` | the same names in snake case |
| `configureCsv()` | `configure_csv()`, `csv(CsvConfig)` |
| `headerStyle()`, `rowsStyle()`, `setHeaderColumnStyles()`, `setColumnStyles()` | the same names in snake case; `Style`, `Color`, `Border` |
| `setColumnWidth()`, `setColumnWidthForRange()` (through `configureOptionsUsing`) | `set_column_width()`, `set_column_width_for_range()` |
| `autoSizeColumns()` | `auto_size_columns()`, `auto_size_columns_with()` |
| `stringValues()`, `setColumnFormat()`, `escapeFormulas()`, `hideColumnsPrefixedWith()` | the same names in snake case |
| A raw OpenSpout `Cell` in a row | `Cell`, `Cell::styled`, `Cell::formula` |
| Global `fastexcel()` helper and the Facade | `fastexcel()`; Laravel Rust has no facades |

### Not ported, and why

- **Eloquent models, queries and `LazyCollection` as export data.** Laravel Rust's database layer is async and has no
  Eloquent. Models are exported through `IntoRow` or `serde`, and an async cursor through the push `Exporter`, which
  takes rows one at a time from an `await` loop.
- **`configureReaderUsing`, `configureWriterUsing`, `configureOptionsUsing`.** They hand out OpenSpout objects, which
  do not exist here. What they were used for in the PHP README has explicit methods: `configure_csv`,
  `set_column_width`, `set_column_width_for_range`, `right_to_left`.
- **Styles in ods and csv.** csv has no styles. ods files are written by this crate (no maintained ods writer exists in
  Rust) and carry values, dates, formulas and column widths, but ignore cell styles. Auto sizing is xlsx only, as in the
  PHP package.
- **`withSheetsNames()` and `withSheetContext()` as switches.** `import_sheets` always returns names and
  `import_sheets_with` always passes the sheet name.
- **A chunk streamed HTTP response.** xlsx and ods are zip archives that are written seekably, and bridging a blocking
  writer to an async response needs a runtime of its own. `download` builds the file in memory; use a file and
  `File::download(path).delete_after_send()` for very large exports.
- **Importing `xls` and `xlsb`.** The PHP package does not read them either.

### Differences you may notice

- Empty cells import as `Value::Null`, in every format. `Row::string` returns `""` for them.
- Excel durations import as a number of days and times of day (a value below one day) as `HH:MM:SS` text.
- A csv with blank lines does not count them for row numbers.
- A missing sheet is an error (`Error::SheetNotFound`) instead of an empty result.
- Invalid options (a bad column reference, an unknown charset) are returned by the next import or export instead of
  being thrown while chaining.
- Dates outside Excel's range (before 1900) are written as text.
- Rows are `Row` values with ordered columns, not PHP arrays; a repeated column name is kept.

## Feature flags

| Feature | Default | Enables |
| --- | --- | --- |
| `laravel` | yes | `FastExcelServiceProvider`, `FastExcelFactory`, `FastExcelConfig`, `FastExcel::configured`, `FastExcel::download` and `Input::upload`. Also enables `serde` and `jiff`. |
| `serde` | via `laravel` | `Row::from_serialize` and `Sheet::from_serialize`. |
| `jiff` | via `laravel` | Conversions between `DateTime` and `jiff::civil::DateTime`, `jiff::civil::Date`, `jiff::Timestamp` and `jiff::ZonedDateTime`. |

With `--no-default-features` you get the whole spreadsheet core: `FastExcel`, `Row`, `Value`, `Sheet`,
`SheetCollection`, `Style`, `Exporter`, `Input`, `Format` and the csv, xlsx and ods readers and writers.

## Libraries

| Format | Library |
| --- | --- |
| xlsx write | [`rust_xlsxwriter`](https://crates.io/crates/rust_xlsxwriter), in constant memory mode |
| xlsx and ods read | [`calamine`](https://crates.io/crates/calamine); the sheet XML of an xlsx is streamed |
| csv | [`csv`](https://crates.io/crates/csv) to read, a small writer in this crate that follows the dialect settings |
| csv charsets | [`encoding_rs`](https://crates.io/crates/encoding_rs) and [`encoding_rs_io`](https://crates.io/crates/encoding_rs_io) |
| ods write | this crate, with [`zip`](https://crates.io/crates/zip) |

## Testing

```shell
cargo test
cargo test --no-default-features
```

Round trips for every format, every import and export option, styles checked in the written XML, the csv dialect and
charsets, streaming, and the Laravel integration (config, factory, downloads, an uploaded file through a real route) all
run offline.

## OzSuite packages

OzSuite is a family of open-source packages for Laravel Rust, maintained by Özkan Özcan. The full, up-to-date list lives at [ozkanozcan/laravel-rust-packages](https://github.com/ozkanozcan/laravel-rust-packages).

## Support and custom work

This package is built and maintained by [Özkan Özcan](https://ozkanozcan.com). See it running in the
[live demo](https://rustdemo.ozkanozcan.com).

Need a fix sooner, a custom feature, a port of another Laravel package, or a project moved to Laravel Rust?
[Hire me](https://ozkanozcan.com/laravel-rust/?utm_source=github&utm_medium=readme&utm_campaign=laravel-fastexcel-rust): I reply within one working day.

## License

MIT. See [LICENSE](LICENSE). The API mirrors `rap2hpoutre/fast-excel` (MIT, Copyright (c) 2017-present Raphaël Huchet);
its notice and the libraries used are in [NOTICE](NOTICE).
