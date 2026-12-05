use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::style::Style;
use crate::value::Value;

/// One cell of a row: a [`Value`] and an optional [`Style`], the counterpart of OpenSpout's `Cell`.
///
/// Anything that converts to a `Value` converts to a `Cell`, so `row.push("name", "Ada")` works and
/// `row.push("name", Cell::styled("Ada", Style::new().font_bold()))` styles one cell.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cell {
    /// The value.
    pub value: Value,
    /// The style of this cell; layered over the rows and column styles on export.
    pub style: Option<Box<Style>>,
}

impl Cell {
    /// A cell without a style of its own.
    #[must_use]
    pub fn new(value: impl Into<Value>) -> Self {
        Self {
            value: value.into(),
            style: None,
        }
    }

    /// A cell with a style.
    #[must_use]
    pub fn styled(value: impl Into<Value>, style: Style) -> Self {
        Self {
            value: value.into(),
            style: Some(Box::new(style)),
        }
    }

    /// A formula cell, for example `Cell::formula("SUM(A2:A9)")`.
    #[must_use]
    pub fn formula(formula: impl Into<String>) -> Self {
        Self::new(Value::Formula(formula.into()))
    }

    /// Sets the style of the cell.
    #[must_use]
    pub fn with_style(mut self, style: Style) -> Self {
        self.style = Some(Box::new(style));
        self
    }
}

impl<T: Into<Value>> From<T> for Cell {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

/// One spreadsheet row: cells in column order, with optional column names.
///
/// A row read from a file with a header row carries the headers as keys (shared between all rows of the import). A
/// row without keys is positional. Build one with [`row!`](crate::row), [`Row::from_pairs`] or [`Row::list`].
///
/// ```
/// use laravel_fastexcel::{Row, row};
///
/// let user = row! { "id" => 1, "name" => "Jane" };
/// assert_eq!(user.get("name").and_then(|v| v.as_str()), Some("Jane"));
///
/// let list = row![1, 2, 3];
/// assert!(list.is_positional());
/// ```
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Row {
    keys: Option<Arc<Vec<String>>>,
    cells: Vec<Cell>,
}

impl Row {
    /// An empty row.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A positional row, without column names.
    pub fn list<I>(values: I) -> Self
    where
        I: IntoIterator,
        I::Item: Into<Cell>,
    {
        Self {
            keys: None,
            cells: values.into_iter().map(Into::into).collect(),
        }
    }

    /// A keyed row from name and value pairs, in order. A repeated name is kept: every pair is a column.
    pub fn from_pairs<I, K, V>(pairs: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<Cell>,
    {
        let mut row = Self::new();
        for (key, value) in pairs {
            row.push(key, value);
        }
        row
    }

    pub(crate) fn from_parts(keys: Option<Arc<Vec<String>>>, cells: Vec<Cell>) -> Self {
        Self { keys, cells }
    }

    /// Adds a named column at the end. On a positional row with cells, the existing cells keep working as unnamed
    /// leading columns that are named `column_N`.
    pub fn push(&mut self, key: impl Into<String>, value: impl Into<Cell>) -> &mut Self {
        let keys = self.keys.get_or_insert_with(Arc::default);
        let keys = Arc::make_mut(keys);
        while keys.len() < self.cells.len() {
            keys.push(format!("column_{}", keys.len() + 1));
        }
        keys.push(key.into());
        self.cells.push(value.into());
        self
    }

    /// Builder form of [`Row::push`].
    #[must_use]
    pub fn with(mut self, key: impl Into<String>, value: impl Into<Cell>) -> Self {
        self.push(key, value);
        self
    }

    /// Sets the value of the first column with this name, or adds the column.
    pub fn set(&mut self, key: &str, value: impl Into<Cell>) -> &mut Self {
        match self.position(key) {
            Some(index) => self.cells[index] = value.into(),
            None => {
                self.push(key, value);
            }
        }
        self
    }

    /// Adds an unnamed cell at the end of a positional row.
    pub fn push_value(&mut self, value: impl Into<Cell>) -> &mut Self {
        self.cells.push(value.into());
        if let Some(keys) = &mut self.keys {
            let keys = Arc::make_mut(keys);
            keys.push(format!("column_{}", self.cells.len()));
        }
        self
    }

    /// The column names, or an empty slice for a positional row.
    #[must_use]
    pub fn keys(&self) -> &[String] {
        self.keys.as_deref().map_or(&[], Vec::as_slice)
    }

    pub(crate) fn shared_keys(&self) -> Option<&Arc<Vec<String>>> {
        self.keys.as_ref()
    }

    /// Whether the row has no column names.
    #[must_use]
    pub fn is_positional(&self) -> bool {
        self.keys.is_none()
    }

    /// The number of cells.
    #[must_use]
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    /// Whether the row has no cells.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    fn position(&self, key: &str) -> Option<usize> {
        self.keys()
            .iter()
            .position(|name| name == key)
            .filter(|index| *index < self.cells.len())
    }

    /// The value of the first column with this name.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.position(key).map(|index| &self.cells[index].value)
    }

    /// The value at a 0-based position.
    #[must_use]
    pub fn at(&self, index: usize) -> Option<&Value> {
        self.cells.get(index).map(|cell| &cell.value)
    }

    /// The cells, with their styles.
    #[must_use]
    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    /// The values in column order.
    pub fn values(&self) -> impl ExactSizeIterator<Item = &Value> {
        self.cells.iter().map(|cell| &cell.value)
    }

    /// Name and value pairs; the name is `None` for a positional row.
    pub fn iter(&self) -> impl Iterator<Item = (Option<&str>, &Value)> {
        let keys = self.keys();
        self.cells
            .iter()
            .enumerate()
            .map(move |(index, cell)| (keys.get(index).map(String::as_str), &cell.value))
    }

    /// Name and cell pairs, consuming the row; a positional row is named `column_1`, `column_2`, and so on.
    pub(crate) fn into_iter_cells(self) -> impl Iterator<Item = (String, Cell)> {
        let keys = self.keys;
        self.cells.into_iter().enumerate().map(move |(index, cell)| {
            let key = keys
                .as_ref()
                .and_then(|keys| keys.get(index).cloned())
                .unwrap_or_else(|| format!("column_{}", index + 1));
            (key, cell)
        })
    }

    /// The cells, consuming the row.
    #[must_use]
    pub fn into_cells(self) -> Vec<Cell> {
        self.cells
    }

    /// The values, consuming the row.
    #[must_use]
    pub fn into_values(self) -> Vec<Value> {
        self.cells.into_iter().map(|cell| cell.value).collect()
    }

    /// Name and value pairs, consuming the row. A positional row is named `column_1`, `column_2` and so on.
    #[must_use]
    pub fn into_pairs(self) -> Vec<(String, Value)> {
        let keys = self.keys;
        self.cells
            .into_iter()
            .enumerate()
            .map(|(index, cell)| {
                let key = keys
                    .as_ref()
                    .and_then(|keys| keys.get(index).cloned())
                    .unwrap_or_else(|| format!("column_{}", index + 1));
                (key, cell.value)
            })
            .collect()
    }

    /// The cell as text: a missing column or an empty cell is an empty string.
    #[must_use]
    pub fn string(&self, key: &str) -> String {
        self.get(key)
            .map(|value| value.to_text().into_owned())
            .unwrap_or_default()
    }

    /// The cell as a whole number, see [`Value::as_i64`].
    #[must_use]
    pub fn int(&self, key: &str) -> Option<i64> {
        self.get(key).and_then(Value::as_i64)
    }

    /// The cell as a number, see [`Value::as_f64`].
    #[must_use]
    pub fn float(&self, key: &str) -> Option<f64> {
        self.get(key).and_then(Value::as_f64)
    }

    /// The cell as a boolean, see [`Value::as_bool`].
    #[must_use]
    pub fn bool(&self, key: &str) -> Option<bool> {
        self.get(key).and_then(Value::as_bool)
    }

    /// Serializes any `serde::Serialize` value into a keyed row: a struct or a map becomes one column per field,
    /// nested values become compact JSON text. Field order is kept.
    ///
    /// Anything else (a number, a list) becomes a single positional cell.
    ///
    /// # Errors
    ///
    /// The serializer's error, for example a map with keys that are not text.
    #[cfg(feature = "serde")]
    pub fn from_serialize<T: serde::Serialize>(value: &T) -> Result<Self, serde_json::Error> {
        fn scalar(value: serde_json::Value) -> Value {
            match value {
                serde_json::Value::Null => Value::Null,
                serde_json::Value::Bool(flag) => Value::Bool(flag),
                serde_json::Value::Number(number) => number
                    .as_i64()
                    .map(Value::Int)
                    .or_else(|| number.as_f64().map(Value::from))
                    .unwrap_or_else(|| Value::String(number.to_string())),
                serde_json::Value::String(text) => Value::String(text),
                other @ (serde_json::Value::Array(_) | serde_json::Value::Object(_)) => {
                    Value::String(other.to_string())
                }
            }
        }

        Ok(match serde_json::to_value(value)? {
            serde_json::Value::Object(map) => {
                Self::from_pairs(map.into_iter().map(|(key, value)| (key, scalar(value))))
            }
            other => Self::list([scalar(other)]),
        })
    }
}

impl IntoIterator for Row {
    type Item = (String, Value);
    type IntoIter = std::vec::IntoIter<(String, Value)>;

    fn into_iter(self) -> Self::IntoIter {
        self.into_pairs().into_iter()
    }
}

/// A value that can be exported as one row.
///
/// Implemented for [`Row`], lists of values, lists and maps of name and value pairs. Implement it for your own
/// types (or models) to export them directly; the `serde` feature adds [`Row::from_serialize`] for anything that
/// implements `Serialize`.
///
/// ```
/// use laravel_fastexcel::{IntoRow, Row};
///
/// struct User { name: String, email: String }
///
/// impl IntoRow for User {
///     fn into_row(self) -> Row {
///         Row::new().with("Name", self.name).with("Email", self.email)
///     }
/// }
/// ```
pub trait IntoRow {
    /// Turns the value into a row.
    fn into_row(self) -> Row;
}

impl IntoRow for Row {
    fn into_row(self) -> Row {
        self
    }
}

impl IntoRow for Vec<Value> {
    fn into_row(self) -> Row {
        Row::list(self)
    }
}

impl IntoRow for Vec<Cell> {
    fn into_row(self) -> Row {
        Row::list(self)
    }
}

impl<const N: usize> IntoRow for [Value; N] {
    fn into_row(self) -> Row {
        Row::list(self)
    }
}

impl<K: Into<String>, V: Into<Cell>> IntoRow for Vec<(K, V)> {
    fn into_row(self) -> Row {
        Row::from_pairs(self)
    }
}

impl<K: Into<String>, V: Into<Cell>, const N: usize> IntoRow for [(K, V); N] {
    fn into_row(self) -> Row {
        Row::from_pairs(self)
    }
}

impl<K: Into<String>, V: Into<Cell>> IntoRow for BTreeMap<K, V> {
    /// Rows come out in key order.
    fn into_row(self) -> Row {
        Row::from_pairs(self)
    }
}

impl<K: Into<String>, V: Into<Cell>, S> IntoRow for HashMap<K, V, S> {
    /// A `HashMap` has no order, so its columns are in arbitrary order. Use a `Vec` of pairs or a [`Row`] when
    /// the order matters.
    fn into_row(self) -> Row {
        Row::from_pairs(self)
    }
}

/// Builds a [`Row`]: named columns with `=>`, or positional values.
///
/// ```
/// use laravel_fastexcel::row;
///
/// let keyed = row! { "id" => 1, "name" => "Jane" };
/// let positional = row![1, "Jane"];
/// assert_eq!(keyed.len(), positional.len());
/// ```
#[macro_export]
macro_rules! row {
    () => { $crate::Row::new() };
    ($($key:expr => $value:expr),+ $(,)?) => {{
        let mut row = $crate::Row::new();
        $(row.push($key, $value);)+
        row
    }};
    ($($value:expr),+ $(,)?) => {
        $crate::Row::list([$($crate::Cell::from($value)),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyed_rows_look_up_by_name_and_position() {
        let row = row! { "id" => 1, "name" => "Jane", "id" => 2 };

        assert_eq!(row.get("id"), Some(&Value::Int(1)), "the first column with a name wins");
        assert_eq!(row.at(2), Some(&Value::Int(2)));
        assert_eq!(row.keys(), ["id", "name", "id"]);
        assert_eq!(row.string("name"), "Jane");
        assert_eq!(row.string("missing"), "");
        assert_eq!(row.int("id"), Some(1));
        assert_eq!(row.float("id"), Some(1.0));
        assert_eq!(row.bool("missing"), None);
        assert!(!row.is_positional() && !row.is_empty());
    }

    #[test]
    fn set_replaces_or_adds() {
        let mut row = row! { "a" => 1 };
        row.set("a", 2).set("b", 3);

        assert_eq!(
            row.into_pairs(),
            [("a".to_owned(), Value::Int(2)), ("b".to_owned(), Value::Int(3))]
        );
    }

    #[test]
    fn a_positional_row_gains_names_when_a_named_cell_is_added() {
        let mut row = row![10, 20];
        assert!(row.is_positional());
        row.push("third", 30);

        assert_eq!(row.keys(), ["column_1", "column_2", "third"]);
        assert_eq!(row.at(0), Some(&Value::Int(10)));
    }

    #[test]
    fn push_value_on_a_keyed_row_names_the_column() {
        let mut row = row! { "a" => 1 };
        row.push_value(2);

        assert_eq!(row.keys(), ["a", "column_2"]);
    }

    #[test]
    fn rows_iterate_as_pairs() {
        let row = row! { "a" => 1, "b" => "x" };
        let pairs: Vec<_> = row
            .iter()
            .map(|(key, value)| (key.map(str::to_owned), value.clone()))
            .collect();

        assert_eq!(
            pairs,
            [
                (Some("a".into()), Value::Int(1)),
                (Some("b".into()), Value::String("x".into()))
            ]
        );
        assert_eq!(row.clone().into_iter().count(), 2);
        assert_eq!(row.into_values(), [Value::Int(1), Value::String("x".into())]);
    }

    #[test]
    fn cells_carry_styles() {
        let cell = Cell::styled("x", Style::new().font_bold());
        assert!(cell.style.is_some());
        assert!(Cell::new("x").style.is_none());
        assert_eq!(Cell::formula("A1+1").value, Value::Formula("A1+1".into()));
        assert!(Cell::from(5).with_style(Style::new().font_italic()).style.is_some());
    }

    #[test]
    fn maps_and_pairs_become_rows() {
        let from_map = BTreeMap::from([("b", 2), ("a", 1)]).into_row();
        assert_eq!(from_map.keys(), ["a", "b"]);
        assert_eq!(vec![("x", 1)].into_row().keys(), ["x"]);
        assert_eq!([("y", 1)].into_row().keys(), ["y"]);
        assert_eq!(HashMap::from([("z", 1)]).into_row().keys(), ["z"]);
        assert!(vec![Value::Int(1)].into_row().is_positional());
        assert!(vec![Cell::new(1)].into_row().is_positional());
        assert_eq!(row![].len(), 0);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serializable_values_become_rows() {
        #[derive(serde::Serialize)]
        struct Item {
            b: u8,
            a: Option<&'static str>,
            nested: Vec<u8>,
        }
        let row = Row::from_serialize(&Item {
            b: 1,
            a: None,
            nested: vec![1, 2],
        })
        .unwrap();

        assert_eq!(row.keys(), ["b", "a", "nested"], "declaration order, not alphabetical");
        assert_eq!(row.get("a"), Some(&Value::Null));
        assert_eq!(row.string("nested"), "[1,2]");
        assert!(Row::from_serialize(&5).unwrap().is_positional());
    }
}
