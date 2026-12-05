use crate::format::Format;

/// The crate's result type.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Everything that can go wrong while importing or exporting.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// Reading or writing a file or stream failed.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// The xlsx writer rejected the data (sheet name, row or column limit, temporary file).
    #[error("xlsx write error: {0}")]
    XlsxWrite(#[from] rust_xlsxwriter::XlsxError),
    /// The file is not a readable xlsx workbook.
    #[error("xlsx read error: {0}")]
    XlsxRead(#[from] calamine::XlsxError),
    /// The file is not a readable ods spreadsheet.
    #[error("ods read error: {0}")]
    OdsRead(#[from] calamine::OdsError),
    /// The csv data is malformed.
    #[error("csv error: {0}")]
    Csv(#[from] csv::Error),
    /// The ods archive could not be written.
    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),
    /// The file format could not be determined from the name or the content.
    #[error("unknown file format: {0}")]
    UnknownFormat(String),
    /// A format without sheets (csv) was given more than one sheet.
    #[error("the {0} format does not support multiple sheets, use xlsx or ods")]
    MultipleSheets(Format),
    /// The selected sheet does not exist in the file.
    #[error("sheet not found: {0}")]
    SheetNotFound(String),
    /// An option is out of range or not usable together with another one.
    #[error("invalid option: {0}")]
    InvalidOption(String),
    /// A column reference is neither a letter reference such as `AB` nor a number from 1.
    #[error("invalid column reference: {0}")]
    InvalidColumn(String),
    /// The csv charset name is unknown, or cannot be written (UTF-16).
    #[error("unsupported csv encoding: {0}")]
    Encoding(String),
    /// The option or operation does not work with the chosen format.
    #[error("not supported: {0}")]
    Unsupported(String),
    /// A row callback or a row source failed.
    #[error("row callback failed: {0}")]
    Callback(#[source] Box<dyn std::error::Error + Send + Sync>),
}

impl Error {
    /// Wraps an error returned by a row callback or a fallible row source.
    pub fn callback(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Self {
        Self::Callback(error.into())
    }
}
