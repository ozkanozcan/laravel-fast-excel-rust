# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project follows
[Semantic Versioning](https://semver.org/) (0.x releases may change the API between minor versions).

## [0.1.4] - 2026-12-25

### Changed

- Accept Laravel Rust 0.5 as well as 0.1 to 0.4 (`laravel-rust = ">=0.1, <0.6"`). No code changes; the package builds
  and its tests pass on 0.5.

## [0.1.3] - 2026-12-18

### Changed

- The `laravel` feature now accepts Laravel Rust 0.4 as well as 0.1 to 0.3 (`laravel-rust = ">=0.1, <0.5"`). No
  code changes; the package builds and its tests pass on 0.4.

## [0.1.2] - 2026-12-09

### Changed

- The `laravel` feature now accepts Laravel Rust 0.3 as well as 0.1 and 0.2 (`laravel-rust = ">=0.1, <0.4"`). No
  code changes; the package builds and its tests pass on 0.3.

## [0.1.1] - 2026-12-05

### Changed

- The `laravel` feature now accepts Laravel Rust 0.2 as well as 0.1 (`laravel-rust = ">=0.1, <0.3"`). No code
  changes; the package builds and its tests pass on both lines.

## [0.1.0] - 2026-12-05

First release: the API of `rap2hpoutre/fast-excel` for Laravel Rust.

### Added

- `FastExcel`: export to xlsx, csv and ods (`export`, `export_to`, `export_to_vec`, `export_csv_to`, the push
  `Exporter`), import from the same formats (`import`, `import_map`, `import_with`, `import_sheets`,
  `import_sheets_with`, `import_lazy`) from paths, bytes and readers (`Input`).
- Rows and values: `Row`, `Cell`, `Value`, `DateTime`, the `row!` macro, `IntoRow` for lists, pairs and maps,
  `Row::from_serialize` and `Sheet::from_serialize` (`serde` feature), `jiff` conversions (`jiff` feature).
- Sheets: `Sheet` (iterators, fallible sources, `map` callbacks that skip rows), `SheetCollection`, `ImportedSheets`.
- Import options: `sheet`, `without_headers`, `start_row`, `header_row`, `limit_rows`, `limit_columns`, `only_columns`,
  `transpose`, with the header normalization of the PHP package (`column_N`, `Name_2`).
- Export options: `header_style`, `rows_style`, `set_header_column_styles`, `set_column_styles`, `string_values`,
  `set_column_format`, `escape_formulas`, `hide_columns_prefixed_with`, `auto_size_columns`, `set_column_width`,
  `set_column_width_for_range`, `right_to_left`, `transpose`.
- `Style`, `Color`, `Border`: the OpenSpout style properties, layered rows, column and cell styles.
- csv: `configure_csv` (delimiter, enclosure, charset, byte order mark), charsets from the WHATWG list, UTF-16 reading.
- `laravel` feature: `FastExcelConfig` (`FASTEXCEL_*`), `FastExcelServiceProvider`, `FastExcelFactory`,
  `FastExcel::configured`, `FastExcel::download` and `Input::upload`.
- NOTICE with the `rap2hpoutre/fast-excel` copyright and license text.

### Not ported

- Eloquent models and queries as export data, the `configureReaderUsing`, `configureWriterUsing` and
  `configureOptionsUsing` hooks, styles in ods, auto sizing in ods and a chunk streamed HTTP response. See the README.
