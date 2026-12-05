use ::laravel::config::Section;

use crate::error::Error;
use crate::fastexcel::FastExcel;
use crate::format::CsvConfig;
use crate::options::Options;

/// The `fastexcel` configuration section, read from the environment (the PHP package has no config file; these are
/// the defaults of every [`FastExcel`] the [`FastExcelFactory`](crate::FastExcelFactory) makes).
///
/// Change single fields in `src/app.rs` with `config.section_mut::<FastExcelConfig>().csv_bom = false`.
#[derive(Debug, Clone, Section)]
pub struct FastExcelConfig {
    /// The csv field delimiter, one ASCII character.
    #[env("FASTEXCEL_CSV_DELIMITER", default = ',')]
    pub csv_delimiter: char,
    /// The csv enclosure, one ASCII character.
    #[env("FASTEXCEL_CSV_ENCLOSURE", default = '"')]
    pub csv_enclosure: char,
    /// The csv charset when reading and writing: `UTF-8`, `ISO-8859-9`, `windows-1254`, `gbk` and so on.
    #[env("FASTEXCEL_CSV_ENCODING", default = "UTF-8")]
    pub csv_encoding: String,
    /// Write a UTF-8 byte order mark at the start of csv files, which makes Excel open them as UTF-8.
    #[env("FASTEXCEL_CSV_BOM", default = true)]
    pub csv_bom: bool,
    /// Write text that starts with `=` as text instead of a formula.
    #[env("FASTEXCEL_ESCAPE_FORMULAS", default = false)]
    pub escape_formulas: bool,
    /// Write every number as a text cell.
    #[env("FASTEXCEL_STRING_VALUES", default = false)]
    pub string_values: bool,
    /// Size xlsx columns to their widest value.
    #[env("FASTEXCEL_AUTO_SIZE_COLUMNS", default = false)]
    pub auto_size_columns: bool,
    /// The widest an auto sized column gets, in characters.
    #[env("FASTEXCEL_AUTO_SIZE_MAX_WIDTH", default = 60.0)]
    pub auto_size_max_width: f64,
    /// The narrowest an auto sized column gets, in characters.
    #[env("FASTEXCEL_AUTO_SIZE_MIN_WIDTH", default = 0.0)]
    pub auto_size_min_width: f64,
    /// Leave columns whose name starts with this prefix out of exports. Unset keeps every column.
    #[env("FASTEXCEL_HIDE_PREFIX")]
    pub hide_prefix: Option<String>,
    /// Make xlsx sheets right to left.
    #[env("FASTEXCEL_RIGHT_TO_LEFT", default = false)]
    pub right_to_left: bool,
}

impl FastExcelConfig {
    /// The settings as core [`Options`].
    #[must_use]
    pub fn options(&self) -> Options {
        self.apply(FastExcel::new()).options()
    }

    /// A [`FastExcel`] with these settings.
    #[must_use]
    pub fn make(&self) -> FastExcel {
        self.apply(FastExcel::new())
    }

    fn apply(&self, excel: FastExcel) -> FastExcel {
        let mut excel = excel.csv(CsvConfig {
            delimiter: self.csv_delimiter,
            enclosure: self.csv_enclosure,
            encoding: self.csv_encoding.clone(),
            bom: self.csv_bom,
        });
        if self.escape_formulas {
            excel = excel.escape_formulas();
        }
        if self.string_values {
            excel = excel.string_values();
        }
        if self.auto_size_columns {
            excel = excel.auto_size_columns_with(true, self.auto_size_max_width, self.auto_size_min_width);
        }
        if let Some(prefix) = self.hide_prefix.as_deref().filter(|prefix| !prefix.is_empty()) {
            excel = excel.hide_columns_prefixed_with(prefix);
        }
        if self.right_to_left {
            excel = excel.right_to_left();
        }

        excel
    }

    /// Checks the section, so a mistake in `.env` shows up at boot and not at the first export.
    ///
    /// # Errors
    ///
    /// The error the first import or export would return.
    pub fn validate(&self) -> Result<(), Error> {
        self.make().check()
    }
}
