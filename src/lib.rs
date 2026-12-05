//! Fast Excel import and export for [Laravel Rust](https://laravel.com/rust): xlsx, csv and ods, a port of
//! [rap2hpoutre/fast-excel](https://github.com/rap2hpoutre/fast-excel).
//!
//! The crate has two layers:
//!
//! - The **core** ([`FastExcel`], [`Row`], [`Sheet`], [`Style`], [`Exporter`]) does not depend on any framework and
//!   compiles with `--no-default-features`. Rows stream in and out one at a time.
//! - The **`laravel` feature** (on by default) adds [`integration`]: the `fastexcel` config section,
//!   [`FastExcelServiceProvider`], the [`FastExcelFactory`] singleton and download responses.
//!
//! ```
//! use laravel_fastexcel::{FastExcel, Format, row};
//!
//! # fn main() -> laravel_fastexcel::Result<()> {
//! let list = vec![
//!     row! { "id" => 1, "name" => "Jane" },
//!     row! { "id" => 2, "name" => "John" },
//! ];
//!
//! let csv = FastExcel::new().data(list).export_to_vec(Format::Csv)?;
//! assert!(csv.ends_with(b"id,name\n1,Jane\n2,John\n"));
//! # Ok(())
//! # }
//! ```

mod error;
mod export;
mod fastexcel;
mod format;
mod import;
mod input;
mod options;
mod row;
mod sheet;
mod style;
mod value;

#[cfg(feature = "laravel")]
pub mod integration;

pub use error::{Error, Result};
pub use export::{Exporter, SeekWrite};
pub use fastexcel::{FastExcel, fastexcel};
pub use format::{CsvConfig, Format, ValueFormat};
pub use import::{LazyRows, ReadSeek};
pub use input::Input;
pub use options::{ColumnRef, Options, SheetSelector};
pub use row::{Cell, IntoRow, Row};
pub use sheet::{ImportedSheet, ImportedSheets, IntoSheets, Sheet, SheetCollection};
pub use style::{Align, Border, BorderSide, BorderStyle, BorderWidth, Color, Style, VerticalAlign};
pub use value::{DateTime, Value};

#[cfg(feature = "laravel")]
pub use integration::{FastExcelConfig, FastExcelFactory, FastExcelServiceProvider};
