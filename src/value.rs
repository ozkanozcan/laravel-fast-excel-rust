use std::borrow::Cow;
use std::fmt;

/// A date and time without a time zone, the way spreadsheets store them.
///
/// Excel and ODS know no time zones and keep milliseconds at best, so this type does the same. With the `jiff`
/// feature it converts from and to `jiff::civil::DateTime`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DateTime {
    /// Year, 1900 to 9999 in Excel.
    pub year: u16,
    /// Month, 1 to 12.
    pub month: u8,
    /// Day, 1 to 31.
    pub day: u8,
    /// Hour, 0 to 23.
    pub hour: u8,
    /// Minute, 0 to 59.
    pub minute: u8,
    /// Second, 0 to 59.
    pub second: u8,
    /// Millisecond, 0 to 999.
    pub millisecond: u16,
}

impl DateTime {
    /// A date at midnight.
    #[must_use]
    pub const fn ymd(year: u16, month: u8, day: u8) -> Self {
        Self {
            year,
            month,
            day,
            hour: 0,
            minute: 0,
            second: 0,
            millisecond: 0,
        }
    }

    /// A date with a time.
    #[must_use]
    pub const fn ymd_hms(year: u16, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> Self {
        Self {
            year,
            month,
            day,
            hour,
            minute,
            second,
            millisecond: 0,
        }
    }

    /// Whether the time of day is midnight, so the value is really a date.
    #[must_use]
    pub const fn is_date(&self) -> bool {
        self.hour == 0 && self.minute == 0 && self.second == 0 && self.millisecond == 0
    }

    /// Parses `YYYY-MM-DD`, `YYYY-MM-DDTHH:MM:SS` or `YYYY-MM-DD HH:MM:SS`, with optional fractional seconds.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (date, time) = match text.split_once(['T', ' ']) {
            Some((date, time)) => (date, Some(time)),
            None => (text, None),
        };
        let mut parts = date.split('-');
        let year: u16 = parts.next()?.parse().ok()?;
        let month: u8 = parts.next()?.parse().ok()?;
        let day: u8 = parts.next()?.parse().ok()?;
        if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return None;
        }
        let mut value = Self::ymd(year, month, day);
        if let Some(time) = time {
            let time = time.trim_end_matches('Z');
            let mut parts = time.split(':');
            value.hour = parts.next()?.parse().ok()?;
            value.minute = parts.next().unwrap_or("0").parse().ok()?;
            let seconds = parts.next().unwrap_or("0");
            let (whole, fraction) = seconds.split_once('.').unwrap_or((seconds, ""));
            value.second = whole.parse().ok()?;
            if !fraction.is_empty() {
                let digits: String = fraction.chars().take(3).collect();
                let scale = 10u16.pow(3 - digits.len() as u32);
                value.millisecond = digits.parse::<u16>().ok()? * scale;
            }
            if value.hour > 23 || value.minute > 59 || value.second > 59 {
                return None;
            }
        }
        Some(value)
    }

    pub(crate) fn from_excel(parts: (u16, u8, u8, u8, u8, u8, u16)) -> Self {
        Self {
            year: parts.0,
            month: parts.1,
            day: parts.2,
            hour: parts.3,
            minute: parts.4,
            second: parts.5,
            millisecond: parts.6,
        }
    }
}

impl fmt::Display for DateTime {
    /// `YYYY-MM-DD` for a date, `YYYY-MM-DD HH:MM:SS` (with `.mmm` when there are milliseconds) otherwise.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)?;
        if !self.is_date() {
            write!(f, " {:02}:{:02}:{:02}", self.hour, self.minute, self.second)?;
            if self.millisecond != 0 {
                write!(f, ".{:03}", self.millisecond)?;
            }
        }
        Ok(())
    }
}

#[cfg(feature = "jiff")]
impl From<jiff::civil::DateTime> for DateTime {
    fn from(value: jiff::civil::DateTime) -> Self {
        Self {
            year: u16::try_from(value.year()).unwrap_or(0),
            month: value.month() as u8,
            day: value.day() as u8,
            hour: value.hour() as u8,
            minute: value.minute() as u8,
            second: value.second() as u8,
            millisecond: (value.subsec_nanosecond() / 1_000_000) as u16,
        }
    }
}

#[cfg(feature = "jiff")]
impl From<jiff::civil::Date> for DateTime {
    fn from(value: jiff::civil::Date) -> Self {
        Self::ymd(
            u16::try_from(value.year()).unwrap_or(0),
            value.month() as u8,
            value.day() as u8,
        )
    }
}

#[cfg(feature = "jiff")]
impl From<jiff::Timestamp> for DateTime {
    /// The UTC date and time of the timestamp.
    fn from(value: jiff::Timestamp) -> Self {
        value.to_zoned_datetime(jiff::tz::TimeZone::UTC).datetime().into()
    }
}

#[cfg(feature = "jiff")]
impl From<jiff::ZonedDateTime> for DateTime {
    /// The local date and time in the value's own time zone.
    fn from(value: jiff::ZonedDateTime) -> Self {
        value.datetime().into()
    }
}

#[cfg(feature = "jiff")]
impl TryFrom<DateTime> for jiff::civil::DateTime {
    type Error = jiff::Error;

    fn try_from(value: DateTime) -> Result<Self, Self::Error> {
        jiff::civil::DateTime::new(
            value.year as i16,
            value.month as i8,
            value.day as i8,
            value.hour as i8,
            value.minute as i8,
            value.second as i8,
            i32::from(value.millisecond) * 1_000_000,
        )
    }
}

/// The value of one cell.
///
/// An empty cell is [`Value::Null`]. Imports return `Null`, `Bool`, `Int`, `Float`, `String` and `DateTime`; a
/// `Formula` only exists for exports.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Value {
    /// An empty cell.
    #[default]
    Null,
    /// A boolean.
    Bool(bool),
    /// A whole number.
    Int(i64),
    /// A decimal number.
    Float(f64),
    /// Text.
    String(String),
    /// A date, or a date with a time.
    DateTime(DateTime),
    /// A formula to write, with or without the leading `=` (export only).
    Formula(String),
}

impl Value {
    /// A formula cell, for example `Value::formula("SUM(A2:A9)")`.
    #[must_use]
    pub fn formula(formula: impl Into<String>) -> Self {
        Self::Formula(formula.into())
    }

    /// Whether the cell is empty: `Null`, or text without characters.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Null => true,
            Self::String(text) => text.is_empty(),
            _ => false,
        }
    }

    /// Whether this is `Null`.
    #[must_use]
    pub const fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    /// The text, when this is a `String`.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(text) => Some(text),
            _ => None,
        }
    }

    /// The number as an `i64`: an `Int`, a `Float` with no fraction, or text that parses as a whole number.
    #[must_use]
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(number) => Some(*number),
            Self::Float(number) if number.fract() == 0.0 && number.abs() < 9.0e15 => Some(*number as i64),
            Self::String(text) => text.trim().parse().ok(),
            Self::Bool(flag) => Some(i64::from(*flag)),
            _ => None,
        }
    }

    /// The number as an `f64`: an `Int`, a `Float`, or text that parses as a number.
    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Int(number) => Some(*number as f64),
            Self::Float(number) => Some(*number),
            Self::String(text) => text.trim().parse().ok(),
            _ => None,
        }
    }

    /// The boolean: a `Bool`, or text `true`, `1`, `yes`, `y` (any case) as true and `false`, `0`, `no`, `n`, empty as false.
    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(flag) => Some(*flag),
            Self::Int(number) => Some(*number != 0),
            Self::Float(number) => Some(*number != 0.0),
            Self::String(text) => match text.trim().to_ascii_lowercase().as_str() {
                "true" | "1" | "yes" | "y" => Some(true),
                "false" | "0" | "no" | "n" | "" => Some(false),
                _ => None,
            },
            _ => None,
        }
    }

    /// The date, when this is a `DateTime`, or text in an ISO date format.
    #[must_use]
    pub fn as_datetime(&self) -> Option<DateTime> {
        match self {
            Self::DateTime(value) => Some(*value),
            Self::String(text) => DateTime::parse(text),
            _ => None,
        }
    }

    /// The text of the cell as written to csv: numbers and dates formatted, `Null` as an empty string, booleans as
    /// `1` and an empty string (what PHP's `fputcsv` writes).
    #[must_use]
    pub fn to_text(&self) -> Cow<'_, str> {
        match self {
            Self::Null => Cow::Borrowed(""),
            Self::Bool(true) => Cow::Borrowed("1"),
            Self::Bool(false) => Cow::Borrowed(""),
            Self::Int(number) => Cow::Owned(number.to_string()),
            Self::Float(number) => Cow::Owned(number.to_string()),
            Self::String(text) => Cow::Borrowed(text),
            Self::DateTime(value) => Cow::Owned(value.to_string()),
            Self::Formula(formula) => {
                if formula.starts_with('=') {
                    Cow::Borrowed(formula)
                } else {
                    Cow::Owned(format!("={formula}"))
                }
            }
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_text())
    }
}

macro_rules! value_from_int {
    ($($ty:ty),*) => {
        $(impl From<$ty> for Value {
            fn from(value: $ty) -> Self {
                Self::Int(i64::from(value))
            }
        })*
    };
}

value_from_int!(i8, i16, i32, i64, u8, u16, u32);

impl From<u64> for Value {
    /// A number above `i64::MAX` becomes text, so it is not rounded.
    fn from(value: u64) -> Self {
        i64::try_from(value).map_or_else(|_| Self::String(value.to_string()), Self::Int)
    }
}

impl From<usize> for Value {
    fn from(value: usize) -> Self {
        Self::from(value as u64)
    }
}

impl From<isize> for Value {
    fn from(value: isize) -> Self {
        Self::Int(value as i64)
    }
}

impl From<f64> for Value {
    /// `NaN` and infinity have no cell representation and become `Null`.
    fn from(value: f64) -> Self {
        if value.is_finite() {
            Self::Float(value)
        } else {
            Self::Null
        }
    }
}

impl From<f32> for Value {
    /// Goes through the shortest decimal form, so `0.1_f32` is `0.1` and not `0.10000000149011612`.
    fn from(value: f32) -> Self {
        if value.is_finite() {
            Self::Float(value.to_string().parse().unwrap_or(f64::from(value)))
        } else {
            Self::Null
        }
    }
}

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Self::String(value.to_owned())
    }
}

impl From<String> for Value {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

impl From<&String> for Value {
    fn from(value: &String) -> Self {
        Self::String(value.clone())
    }
}

impl From<Cow<'_, str>> for Value {
    fn from(value: Cow<'_, str>) -> Self {
        Self::String(value.into_owned())
    }
}

impl From<char> for Value {
    fn from(value: char) -> Self {
        Self::String(value.to_string())
    }
}

impl From<DateTime> for Value {
    fn from(value: DateTime) -> Self {
        Self::DateTime(value)
    }
}

#[cfg(feature = "jiff")]
impl From<jiff::civil::DateTime> for Value {
    fn from(value: jiff::civil::DateTime) -> Self {
        Self::DateTime(value.into())
    }
}

#[cfg(feature = "jiff")]
impl From<jiff::civil::Date> for Value {
    fn from(value: jiff::civil::Date) -> Self {
        Self::DateTime(value.into())
    }
}

#[cfg(feature = "jiff")]
impl From<jiff::Timestamp> for Value {
    fn from(value: jiff::Timestamp) -> Self {
        Self::DateTime(value.into())
    }
}

#[cfg(feature = "jiff")]
impl From<jiff::ZonedDateTime> for Value {
    fn from(value: jiff::ZonedDateTime) -> Self {
        Self::DateTime(value.into())
    }
}

impl<T: Into<Self>> From<Option<T>> for Value {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Null, Into::into)
    }
}

impl From<()> for Value {
    fn from((): ()) -> Self {
        Self::Null
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_parse_in_the_common_iso_forms() {
        assert_eq!(DateTime::parse("2024-02-29"), Some(DateTime::ymd(2024, 2, 29)));
        assert_eq!(
            DateTime::parse("2024-02-29T13:14:15"),
            Some(DateTime::ymd_hms(2024, 2, 29, 13, 14, 15))
        );
        assert_eq!(
            DateTime::parse("2024-02-29 13:14"),
            Some(DateTime::ymd_hms(2024, 2, 29, 13, 14, 0))
        );
        assert_eq!(
            DateTime::parse("2024-02-29T13:14:15.5Z").map(|d| d.millisecond),
            Some(500)
        );
        assert_eq!(
            DateTime::parse("2024-02-29T13:14:15.123456").map(|d| d.millisecond),
            Some(123)
        );
        for bad in [
            "",
            "yesterday",
            "2024-13-01",
            "2024-00-10",
            "2024-02-30T25:00:00",
            "2024-02",
            "2024-02-03-04",
        ] {
            assert_eq!(DateTime::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn dates_display_without_a_time_when_it_is_midnight() {
        assert_eq!(DateTime::ymd(2024, 1, 5).to_string(), "2024-01-05");
        assert_eq!(
            DateTime::ymd_hms(2024, 1, 5, 7, 8, 9).to_string(),
            "2024-01-05 07:08:09"
        );
        let with_millis = DateTime {
            millisecond: 7,
            ..DateTime::ymd_hms(2024, 1, 5, 7, 8, 9)
        };
        assert_eq!(with_millis.to_string(), "2024-01-05 07:08:09.007");
    }

    #[test]
    fn values_convert_from_rust_types() {
        assert_eq!(Value::from(5_u8), Value::Int(5));
        assert_eq!(Value::from(u64::MAX), Value::String(u64::MAX.to_string()));
        assert_eq!(Value::from(usize::MAX), Value::String(usize::MAX.to_string()));
        assert_eq!(Value::from(0.1_f32), Value::Float(0.1));
        assert_eq!(Value::from(f64::NAN), Value::Null);
        assert_eq!(Value::from(f64::INFINITY), Value::Null);
        assert_eq!(Value::from(Some("x")), Value::String("x".into()));
        assert_eq!(Value::from(None::<i32>), Value::Null);
        assert_eq!(Value::from('c'), Value::String("c".into()));
        assert_eq!(Value::from(()), Value::Null);
    }

    #[test]
    fn values_read_as_other_types() {
        assert_eq!(Value::String(" 42 ".into()).as_i64(), Some(42));
        assert_eq!(Value::Float(3.0).as_i64(), Some(3));
        assert_eq!(Value::Float(3.5).as_i64(), None);
        assert_eq!(Value::Int(3).as_f64(), Some(3.0));
        assert_eq!(Value::String("1.5".into()).as_f64(), Some(1.5));
        assert_eq!(Value::String("Yes".into()).as_bool(), Some(true));
        assert_eq!(Value::String("0".into()).as_bool(), Some(false));
        assert_eq!(Value::String("maybe".into()).as_bool(), None);
        assert_eq!(Value::Int(0).as_bool(), Some(false));
        assert_eq!(
            Value::String("2024-01-02".into()).as_datetime(),
            Some(DateTime::ymd(2024, 1, 2))
        );
        assert!(Value::Null.is_empty() && Value::String(String::new()).is_empty() && !Value::Int(0).is_empty());
    }

    #[test]
    fn values_display_as_csv_text() {
        assert_eq!(Value::Bool(true).to_text(), "1");
        assert_eq!(Value::Bool(false).to_text(), "");
        assert_eq!(Value::Float(2.0).to_text(), "2");
        assert_eq!(Value::formula("SUM(A1:A2)").to_text(), "=SUM(A1:A2)");
        assert_eq!(Value::formula("=1+1").to_text(), "=1+1");
        assert_eq!(Value::Null.to_string(), "");
    }

    #[cfg(feature = "jiff")]
    #[test]
    fn jiff_values_convert_both_ways() {
        let civil = jiff::civil::DateTime::new(2024, 2, 29, 13, 14, 15, 250_000_000).unwrap();
        let date_time = DateTime::from(civil);

        assert_eq!(
            date_time,
            DateTime {
                millisecond: 250,
                ..DateTime::ymd_hms(2024, 2, 29, 13, 14, 15)
            }
        );
        assert_eq!(jiff::civil::DateTime::try_from(date_time).unwrap(), civil);
        assert_eq!(
            DateTime::from(jiff::civil::date(2024, 2, 29)),
            DateTime::ymd(2024, 2, 29)
        );
        assert_eq!(
            DateTime::from(jiff::Timestamp::from_second(0).unwrap()),
            DateTime::ymd(1970, 1, 1)
        );
        assert!(jiff::civil::DateTime::try_from(DateTime::ymd(2023, 2, 30)).is_err());
    }
}
