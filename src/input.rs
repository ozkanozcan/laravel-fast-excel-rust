use std::io::{Cursor, Read, Seek};
use std::path::{Path, PathBuf};

use crate::format::Format;
use crate::import::Source;

/// Where an import reads from: a file path, bytes in memory, or a reader.
///
/// A `&str`, `String`, `&Path` or `PathBuf` converts to a path input, so `import("users.xlsx")` works. Without a known
/// file name suffix the format is sniffed from the content (a zip with an OpenDocument mimetype is ods, any other zip
/// is xlsx, anything else is csv); [`Input::format`] states it.
///
/// ```
/// use laravel_fastexcel::{FastExcel, Format, Input};
///
/// # fn main() -> laravel_fastexcel::Result<()> {
/// let csv = b"id,name\n1,Jane\n";
/// let rows = FastExcel::new().import(Input::bytes(csv.to_vec()).format(Format::Csv))?;
/// assert_eq!(rows[0].string("name"), "Jane");
/// # Ok(())
/// # }
/// ```
pub struct Input<'a> {
    pub(crate) source: Source<'a>,
    pub(crate) format: Option<Format>,
}

impl<'a> Input<'a> {
    /// A file.
    #[must_use]
    pub fn path(path: impl Into<PathBuf>) -> Self {
        Self {
            source: Source::Path(path.into()),
            format: None,
        }
    }

    /// A file held in memory, for example an upload.
    #[must_use]
    pub fn bytes(bytes: impl Into<Vec<u8>>) -> Input<'static> {
        Input {
            source: Source::Seekable(Box::new(Cursor::new(bytes.into()))),
            format: None,
        }
    }

    /// Any reader that can seek, such as a `File`, a `Cursor` or a `BufReader` of them. xlsx and ods need `Seek`.
    #[must_use]
    pub fn reader(reader: impl Read + Seek + Send + 'a) -> Self {
        Self {
            source: Source::Seekable(Box::new(reader)),
            format: None,
        }
    }

    /// A reader without `Seek`, such as a network stream. Only csv can be read from it, and it is read once.
    #[must_use]
    pub fn stream(reader: impl Read + Send + 'a) -> Self {
        Self {
            source: Source::Stream(Box::new(reader)),
            format: Some(Format::Csv),
        }
    }

    /// States the format instead of taking it from the file name or the content.
    #[must_use]
    pub fn format(mut self, format: Format) -> Self {
        self.format = Some(format);
        self
    }
}

impl From<&str> for Input<'static> {
    fn from(path: &str) -> Self {
        Self::path(path)
    }
}

impl From<String> for Input<'static> {
    fn from(path: String) -> Self {
        Self::path(path)
    }
}

impl From<&String> for Input<'static> {
    fn from(path: &String) -> Self {
        Self::path(path)
    }
}

impl From<&Path> for Input<'static> {
    fn from(path: &Path) -> Self {
        Self::path(path)
    }
}

impl From<PathBuf> for Input<'static> {
    fn from(path: PathBuf) -> Self {
        Self::path(path)
    }
}

impl From<&PathBuf> for Input<'static> {
    fn from(path: &PathBuf) -> Self {
        Self::path(path)
    }
}

impl std::fmt::Debug for Input<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Input")
            .field("format", &self.format)
            .finish_non_exhaustive()
    }
}
