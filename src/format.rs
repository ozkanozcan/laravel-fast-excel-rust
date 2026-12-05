use std::fmt;
use std::path::Path;
use std::str::FromStr;

use crate::error::{Error, Result};

/// A spreadsheet file format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    /// Excel workbook (Office Open XML).
    Xlsx,
    /// Delimited text.
    Csv,
    /// OpenDocument spreadsheet.
    Ods,
}

impl Format {
    /// The file extension without the dot.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Xlsx => "xlsx",
            Self::Csv => "csv",
            Self::Ods => "ods",
        }
    }

    /// The media type of the format, for a `Content-Type` header.
    #[must_use]
    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            Self::Csv => "text/csv; charset=utf-8",
            Self::Ods => "application/vnd.oasis.opendocument.spreadsheet",
        }
    }

    /// Picks the format from a file name the way the PHP package does: a name ending in `csv` or `ods` (any case) is
    /// that format, a name ending in `xlsx` is xlsx. Any other name gives `None`.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        let lower = name.to_ascii_lowercase();
        if lower.ends_with("csv") {
            Some(Self::Csv)
        } else if lower.ends_with("ods") {
            Some(Self::Ods)
        } else if lower.ends_with("xlsx") {
            Some(Self::Xlsx)
        } else {
            None
        }
    }

    /// [`Format::from_name`] for a path.
    #[must_use]
    pub fn from_path(path: impl AsRef<Path>) -> Option<Self> {
        path.as_ref()
            .file_name()
            .and_then(|name| Self::from_name(&name.to_string_lossy()))
    }

    /// The format an export to this name gets: csv and ods by suffix, everything else xlsx, as in the PHP package.
    #[must_use]
    pub fn for_export(path: impl AsRef<Path>) -> Self {
        Self::from_path(path).unwrap_or(Self::Xlsx)
    }

    /// Decides the format of content without a trustworthy name: a zip with an OpenDocument mimetype is ods, any
    /// other zip is xlsx, everything else is csv.
    #[must_use]
    pub fn sniff(content: &[u8]) -> Self {
        if !content.starts_with(b"PK") {
            return Self::Csv;
        }
        // The mimetype entry is the first entry of an ods archive, stored without compression.
        let head = &content[..content.len().min(256)];
        if head
            .windows(b"application/vnd.oasis.opendocument.spreadsheet".len())
            .any(|window| window == b"application/vnd.oasis.opendocument.spreadsheet")
        {
            Self::Ods
        } else {
            Self::Xlsx
        }
    }
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.extension())
    }
}

impl FromStr for Format {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self> {
        match value.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
            "xlsx" => Ok(Self::Xlsx),
            "csv" => Ok(Self::Csv),
            "ods" => Ok(Self::Ods),
            other => Err(Error::UnknownFormat(other.to_owned())),
        }
    }
}

/// How a column's values are written, see [`FastExcel::column_format`](crate::FastExcel::column_format).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ValueFormat {
    /// Numbers are written as text cells, which keeps leading zeros and long numeric ids.
    String,
    /// Numeric text is written as a number.
    Number,
}

impl FromStr for ValueFormat {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "string" => Ok(Self::String),
            "number" => Ok(Self::Number),
            other => Err(Error::InvalidOption(format!(
                "column format `{other}` is neither `string` nor `number`"
            ))),
        }
    }
}

/// The csv dialect, set with [`FastExcel::configure_csv`](crate::FastExcel::configure_csv).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsvConfig {
    /// Separates fields. ASCII, default `,`.
    pub delimiter: char,
    /// Quotes fields. ASCII, default `"`.
    pub enclosure: char,
    /// A charset label such as `UTF-8`, `ISO-8859-9`, `windows-1254` or `gbk`. Applies when reading and writing.
    pub encoding: String,
    /// Writes a UTF-8 byte order mark first (only for UTF-8). Reading always strips one.
    pub bom: bool,
}

impl Default for CsvConfig {
    fn default() -> Self {
        Self {
            delimiter: ',',
            enclosure: '"',
            encoding: "UTF-8".to_owned(),
            bom: true,
        }
    }
}

impl CsvConfig {
    pub(crate) fn validate(&self) -> Result<&'static encoding_rs::Encoding> {
        for (name, value) in [("delimiter", self.delimiter), ("enclosure", self.enclosure)] {
            if !value.is_ascii() || value == '\n' || value == '\r' {
                return Err(Error::InvalidOption(format!(
                    "csv {name} must be a single ASCII character and no line break"
                )));
            }
        }
        if self.delimiter == self.enclosure {
            return Err(Error::InvalidOption(
                "csv delimiter and enclosure must differ".to_owned(),
            ));
        }

        encoding_rs::Encoding::for_label(self.encoding.trim().as_bytes())
            .ok_or_else(|| Error::Encoding(self.encoding.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_format_comes_from_the_end_of_the_name() {
        assert_eq!(Format::from_name("users.xlsx"), Some(Format::Xlsx));
        assert_eq!(Format::from_name("USERS.CSV"), Some(Format::Csv));
        assert_eq!(Format::from_name("a/b/users.ods"), Some(Format::Ods));
        assert_eq!(Format::from_name("users.txt"), None);
        assert_eq!(Format::for_export("users.txt"), Format::Xlsx);
        assert_eq!(Format::for_export("users"), Format::Xlsx);
        assert_eq!(Format::from_path(std::path::Path::new("/tmp/x.csv")), Some(Format::Csv));
    }

    #[test]
    fn formats_parse_and_describe_themselves() {
        assert_eq!(".XLSX".parse::<Format>().unwrap(), Format::Xlsx);
        assert!("pdf".parse::<Format>().is_err());
        assert_eq!(Format::Csv.to_string(), "csv");
        assert!(Format::Ods.content_type().contains("opendocument"));
    }

    #[test]
    fn content_is_sniffed() {
        assert_eq!(Format::sniff(b"a,b\n1,2"), Format::Csv);
        assert_eq!(Format::sniff(b""), Format::Csv);
        assert_eq!(Format::sniff(b"PK\x03\x04....[Content_Types].xml"), Format::Xlsx);
        let mut ods = b"PK\x03\x04..........mimetype".to_vec();
        ods.extend_from_slice(b"application/vnd.oasis.opendocument.spreadsheet");
        assert_eq!(Format::sniff(&ods), Format::Ods);
    }

    #[test]
    fn value_formats_parse() {
        assert_eq!("String".parse::<ValueFormat>().unwrap(), ValueFormat::String);
        assert_eq!("number".parse::<ValueFormat>().unwrap(), ValueFormat::Number);
        assert!("bool".parse::<ValueFormat>().is_err());
    }
}
