use crate::error::{Error, Result};
use crate::row::{IntoRow, Row};

pub(crate) type RowIter = Box<dyn Iterator<Item = Result<Row>> + Send>;

/// The rows of one sheet to export: a lazy source of rows with an optional sheet name.
///
/// Rows are pulled one at a time while writing, so a generator, a channel or a database cursor that is turned into an
/// iterator is never held in memory as a whole. The iterator must be `Send + 'static`; use `into_iter()` on owned data.
///
/// ```
/// use laravel_fastexcel::{Sheet, row};
///
/// let users = Sheet::new(vec![row! { "id" => 1, "name" => "Jane" }]).named("Users");
/// ```
pub struct Sheet {
    pub(crate) name: Option<String>,
    pub(crate) rows: RowIter,
}

impl Sheet {
    /// A sheet from any collection or iterator of rows ([`IntoRow`]).
    pub fn new<I>(rows: I) -> Self
    where
        I: IntoIterator,
        I::Item: IntoRow,
        I::IntoIter: Send + 'static,
    {
        Self {
            name: None,
            rows: Box::new(rows.into_iter().map(|row| Ok(row.into_row()))),
        }
    }

    /// A sheet from a source that can fail, such as rows read from a database. The first error ends the export and
    /// is returned by it.
    pub fn try_rows<I, T, E>(rows: I) -> Self
    where
        I: IntoIterator<Item = Result<T, E>>,
        I::IntoIter: Send + 'static,
        T: IntoRow,
        E: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        Self {
            name: None,
            rows: Box::new(
                rows.into_iter()
                    .map(|row| row.map(IntoRow::into_row).map_err(Error::callback)),
            ),
        }
    }

    /// A sheet whose rows are made by a callback, like the callback of PHP's `export`: the callback turns each item
    /// into a row, or returns `None` to skip the item.
    ///
    /// ```
    /// use laravel_fastexcel::{Sheet, row};
    ///
    /// let sheet = Sheet::map(vec!["a@x.com", "", "b@x.com"], |email| {
    ///     (!email.is_empty()).then(|| row! { "Email" => email })
    /// });
    /// ```
    pub fn map<I, F, R>(items: I, mut callback: F) -> Self
    where
        I: IntoIterator,
        I::IntoIter: Send + 'static,
        F: FnMut(I::Item) -> Option<R> + Send + 'static,
        R: IntoRow,
    {
        Self {
            name: None,
            rows: Box::new(
                items
                    .into_iter()
                    .filter_map(move |item| callback(item).map(|row| Ok(row.into_row()))),
            ),
        }
    }

    /// [`Sheet::map`] for a callback that can fail.
    pub fn try_map<I, F, R, E>(items: I, mut callback: F) -> Self
    where
        I: IntoIterator,
        I::IntoIter: Send + 'static,
        F: FnMut(I::Item) -> Result<Option<R>, E> + Send + 'static,
        R: IntoRow,
        E: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        Self {
            name: None,
            rows: Box::new(items.into_iter().filter_map(move |item| match callback(item) {
                Ok(Some(row)) => Some(Ok(row.into_row())),
                Ok(None) => None,
                Err(error) => Some(Err(Error::callback(error))),
            })),
        }
    }

    /// A sheet from values that implement `serde::Serialize`, such as models: a struct becomes one row with a column
    /// per field. See [`Row::from_serialize`].
    #[cfg(feature = "serde")]
    pub fn from_serialize<I>(items: I) -> Self
    where
        I: IntoIterator,
        I::Item: serde::Serialize,
        I::IntoIter: Send + 'static,
    {
        Self {
            name: None,
            rows: Box::new(
                items
                    .into_iter()
                    .map(|item| Row::from_serialize(&item).map_err(Error::callback)),
            ),
        }
    }

    /// Names the sheet. Without a name sheets are called `Sheet1`, `Sheet2`, and so on.
    #[must_use]
    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }
}

impl std::fmt::Debug for Sheet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sheet")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// Several sheets to export into one workbook, the `SheetCollection` of the PHP package.
///
/// ```
/// use laravel_fastexcel::{SheetCollection, row};
///
/// let sheets = SheetCollection::new()
///     .sheet("Users", vec![row! { "name" => "Jane" }])
///     .sheet("Projects", vec![row! { "title" => "Rust" }]);
/// ```
#[derive(Debug, Default)]
pub struct SheetCollection {
    pub(crate) sheets: Vec<Sheet>,
}

impl SheetCollection {
    /// An empty collection.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a named sheet.
    #[must_use]
    pub fn sheet<I>(mut self, name: impl Into<String>, rows: I) -> Self
    where
        I: IntoIterator,
        I::Item: IntoRow,
        I::IntoIter: Send + 'static,
    {
        self.sheets.push(Sheet::new(rows).named(name));
        self
    }

    /// Adds a sheet without a name (`Sheet1`, `Sheet2`, ...).
    #[must_use]
    pub fn unnamed<I>(mut self, rows: I) -> Self
    where
        I: IntoIterator,
        I::Item: IntoRow,
        I::IntoIter: Send + 'static,
    {
        self.sheets.push(Sheet::new(rows));
        self
    }

    /// Adds a [`Sheet`] built with [`Sheet::map`] or [`Sheet::try_rows`].
    #[must_use]
    pub fn push(mut self, sheet: Sheet) -> Self {
        self.sheets.push(sheet);
        self
    }

    /// The number of sheets.
    #[must_use]
    pub fn len(&self) -> usize {
        self.sheets.len()
    }

    /// Whether there are no sheets.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sheets.is_empty()
    }
}

impl FromIterator<Sheet> for SheetCollection {
    fn from_iter<T: IntoIterator<Item = Sheet>>(iter: T) -> Self {
        Self {
            sheets: iter.into_iter().collect(),
        }
    }
}

/// Data that can be exported: a collection or iterator of rows (one sheet), a [`Sheet`], or a [`SheetCollection`].
pub trait IntoSheets {
    /// The sheets to export.
    fn into_sheets(self) -> Vec<Sheet>;
}

impl IntoSheets for Sheet {
    fn into_sheets(self) -> Vec<Sheet> {
        vec![self]
    }
}

impl IntoSheets for SheetCollection {
    fn into_sheets(self) -> Vec<Sheet> {
        self.sheets
    }
}

impl<I> IntoSheets for I
where
    I: IntoIterator,
    I::Item: IntoRow,
    I::IntoIter: Send + 'static,
{
    fn into_sheets(self) -> Vec<Sheet> {
        vec![Sheet::new(self)]
    }
}

/// One sheet read by [`FastExcel::import_sheets`](crate::FastExcel::import_sheets).
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedSheet {
    /// The sheet name (`Sheet1` for csv).
    pub name: String,
    /// Its rows.
    pub rows: Vec<Row>,
}

/// The sheets of an imported workbook, in file order, each with its name.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ImportedSheets {
    sheets: Vec<ImportedSheet>,
}

impl ImportedSheets {
    pub(crate) fn new(sheets: Vec<ImportedSheet>) -> Self {
        Self { sheets }
    }

    /// The number of sheets.
    #[must_use]
    pub fn len(&self) -> usize {
        self.sheets.len()
    }

    /// Whether the workbook has no sheets.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sheets.is_empty()
    }

    /// The rows of the sheet with this name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&[Row]> {
        self.sheets
            .iter()
            .find(|sheet| sheet.name == name)
            .map(|sheet| sheet.rows.as_slice())
    }

    /// The sheet names, in file order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.sheets.iter().map(|sheet| sheet.name.as_str())
    }

    /// The sheets in file order.
    pub fn iter(&self) -> std::slice::Iter<'_, ImportedSheet> {
        self.sheets.iter()
    }
}

impl IntoIterator for ImportedSheets {
    type Item = ImportedSheet;
    type IntoIter = std::vec::IntoIter<ImportedSheet>;

    fn into_iter(self) -> Self::IntoIter {
        self.sheets.into_iter()
    }
}

impl<'a> IntoIterator for &'a ImportedSheets {
    type Item = &'a ImportedSheet;
    type IntoIter = std::slice::Iter<'a, ImportedSheet>;

    fn into_iter(self) -> Self::IntoIter {
        self.sheets.iter()
    }
}

impl std::ops::Index<usize> for ImportedSheets {
    type Output = ImportedSheet;

    fn index(&self, index: usize) -> &ImportedSheet {
        &self.sheets[index]
    }
}
