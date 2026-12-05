use std::collections::{BTreeMap, HashMap};

use crate::error::{Error, Result};
use crate::format::{CsvConfig, ValueFormat};
use crate::style::Style;

/// A column of a sheet, as a letter reference (`"H"`, `"AB"`) or a 1-based number (`8`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColumnRef {
    /// A 1-based column number.
    Index(usize),
    /// A letter reference such as `H` or `AB`, any case.
    Letters(String),
}

impl ColumnRef {
    /// The 1-based column number.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidColumn`] for zero, for letters that are not a column (`1A`) and for columns past `XFD`.
    pub fn index(&self) -> Result<usize> {
        const MAX_COLUMN: usize = 16_384;
        match self {
            Self::Index(0) => Err(Error::InvalidColumn("column numbers start at 1".to_owned())),
            Self::Index(index) if *index > MAX_COLUMN => {
                Err(Error::InvalidColumn(format!("{index} is past column XFD")))
            }
            Self::Index(index) => Ok(*index),
            Self::Letters(letters) => {
                let trimmed = letters.trim();
                if trimmed.is_empty() || trimmed.len() > 3 || !trimmed.bytes().all(|byte| byte.is_ascii_alphabetic()) {
                    return Err(Error::InvalidColumn(letters.clone()));
                }
                let index = trimmed.bytes().fold(0usize, |total, byte| {
                    total * 26 + usize::from(byte.to_ascii_uppercase() - b'A') + 1
                });
                if index > MAX_COLUMN {
                    return Err(Error::InvalidColumn(letters.clone()));
                }
                Ok(index)
            }
        }
    }
}

macro_rules! column_from_int {
    ($($ty:ty),*) => {
        $(impl From<$ty> for ColumnRef {
            fn from(value: $ty) -> Self {
                // A negative number is kept as 0 so that it is reported as invalid when it is used.
                Self::Index(usize::try_from(value).unwrap_or(0))
            }
        })*
    };
}

column_from_int!(usize, u8, u16, u32, u64, i32, i64);

impl From<&str> for ColumnRef {
    fn from(value: &str) -> Self {
        Self::Letters(value.to_owned())
    }
}

impl From<String> for ColumnRef {
    fn from(value: String) -> Self {
        Self::Letters(value)
    }
}

/// The sheet to import: a 1-based position or a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SheetSelector {
    /// A 1-based position.
    Position(usize),
    /// A sheet name.
    Name(String),
}

impl Default for SheetSelector {
    fn default() -> Self {
        Self::Position(1)
    }
}

impl From<usize> for SheetSelector {
    fn from(value: usize) -> Self {
        Self::Position(value)
    }
}

impl From<&str> for SheetSelector {
    fn from(value: &str) -> Self {
        Self::Name(value.to_owned())
    }
}

impl From<String> for SheetSelector {
    fn from(value: String) -> Self {
        Self::Name(value)
    }
}

impl std::fmt::Display for SheetSelector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Position(position) => write!(f, "position {position}"),
            Self::Name(name) => write!(f, "`{name}`"),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct AutoSize {
    pub max: f64,
    pub min: f64,
}

#[derive(Debug, Clone)]
pub(crate) enum OptionError {
    Option(String),
    Column(String),
    Encoding(String),
}

impl OptionError {
    pub(crate) fn to_error(&self) -> Error {
        match self {
            Self::Option(message) => Error::InvalidOption(message.clone()),
            Self::Column(reference) => Error::InvalidColumn(reference.clone()),
            Self::Encoding(label) => Error::Encoding(label.clone()),
        }
    }
}

impl From<Error> for OptionError {
    fn from(error: Error) -> Self {
        match error {
            Error::InvalidColumn(reference) => Self::Column(reference),
            Error::Encoding(label) => Self::Encoding(label),
            other => Self::Option(other.to_string()),
        }
    }
}

/// Every setting of a [`FastExcel`](crate::FastExcel), without its data. Cloneable, so a configured instance can
/// serve as a template.
#[derive(Debug, Clone)]
pub struct Options {
    // import
    pub(crate) sheet: SheetSelector,
    pub(crate) with_header: bool,
    pub(crate) start_row: usize,
    pub(crate) header_row: Option<usize>,
    pub(crate) limit_rows: Option<usize>,
    pub(crate) end_column: Option<usize>,
    pub(crate) only_columns: Option<Vec<usize>>,
    pub(crate) transpose: bool,
    // export
    pub(crate) header_style: Option<Style>,
    pub(crate) rows_style: Option<Style>,
    pub(crate) header_column_styles: BTreeMap<usize, Style>,
    pub(crate) column_styles: BTreeMap<usize, Style>,
    pub(crate) string_values: bool,
    pub(crate) escape_formulas: bool,
    pub(crate) column_formats: HashMap<String, ValueFormat>,
    pub(crate) hide_prefix: Option<String>,
    pub(crate) auto_size: Option<AutoSize>,
    pub(crate) column_widths: Vec<(usize, usize, f64)>,
    pub(crate) right_to_left: bool,
    // both
    pub(crate) csv: CsvConfig,
    pub(crate) error: Option<OptionError>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            sheet: SheetSelector::default(),
            with_header: true,
            start_row: 1,
            header_row: None,
            limit_rows: None,
            end_column: None,
            only_columns: None,
            transpose: false,
            header_style: None,
            rows_style: None,
            header_column_styles: BTreeMap::new(),
            column_styles: BTreeMap::new(),
            string_values: false,
            escape_formulas: false,
            column_formats: HashMap::new(),
            hide_prefix: None,
            auto_size: None,
            column_widths: Vec::new(),
            right_to_left: false,
            csv: CsvConfig::default(),
            error: None,
        }
    }
}

impl Options {
    pub(crate) fn fail(&mut self, error: impl Into<OptionError>) {
        if self.error.is_none() {
            self.error = Some(error.into());
        }
    }

    pub(crate) fn check(&self) -> Result<()> {
        self.error.as_ref().map_or(Ok(()), |error| Err(error.to_error()))
    }

    pub(crate) fn header_row_index(&self) -> usize {
        self.header_row.unwrap_or(self.start_row)
    }

    pub(crate) fn first_data_row(&self) -> usize {
        if self.with_header {
            self.start_row.max(self.header_row_index() + 1)
        } else {
            self.start_row
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_references_resolve_to_one_based_indexes() {
        assert_eq!(ColumnRef::from("A").index().unwrap(), 1);
        assert_eq!(ColumnRef::from("z").index().unwrap(), 26);
        assert_eq!(ColumnRef::from("AA").index().unwrap(), 27);
        assert_eq!(ColumnRef::from("XFD").index().unwrap(), 16_384);
        assert_eq!(ColumnRef::from(8).index().unwrap(), 8);
        for bad in [
            ColumnRef::from(0),
            ColumnRef::from(16_385),
            ColumnRef::from("XFE"),
            ColumnRef::from("A1"),
            ColumnRef::from(" "),
            ColumnRef::from(-1),
        ] {
            assert!(bad.index().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_header_and_first_data_row_follow_start_and_header_row() {
        let mut options = Options::default();
        assert_eq!((options.header_row_index(), options.first_data_row()), (1, 2));

        options.start_row = 155;
        assert_eq!((options.header_row_index(), options.first_data_row()), (155, 156));

        options.header_row = Some(1);
        assert_eq!((options.header_row_index(), options.first_data_row()), (1, 155));

        options.with_header = false;
        assert_eq!(options.first_data_row(), 155);
    }

    #[test]
    fn only_the_first_option_error_is_kept() {
        let mut options = Options::default();
        options.fail(Error::InvalidColumn("1A".into()));
        options.fail(Error::InvalidOption("later".into()));

        assert!(matches!(options.check(), Err(Error::InvalidColumn(_))));
    }
}
