use std::fmt;
use std::str::FromStr;

use crate::error::Error;

/// An RGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color(u32);

impl Color {
    /// `000000`.
    pub const BLACK: Self = Self(0x00_00_00);
    /// `FFFFFF`.
    pub const WHITE: Self = Self(0xFF_FF_FF);
    /// `FF0000`.
    pub const RED: Self = Self(0xFF_00_00);
    /// `C00000`.
    pub const DARK_RED: Self = Self(0xC0_00_00);
    /// `FFC000`.
    pub const ORANGE: Self = Self(0xFF_C0_00);
    /// `FFFF00`.
    pub const YELLOW: Self = Self(0xFF_FF_00);
    /// `92D050`.
    pub const LIGHT_GREEN: Self = Self(0x92_D0_50);
    /// `00B050`.
    pub const GREEN: Self = Self(0x00_B0_50);
    /// `00B0F0`.
    pub const LIGHT_BLUE: Self = Self(0x00_B0_F0);
    /// `0070C0`.
    pub const BLUE: Self = Self(0x00_70_C0);
    /// `002060`.
    pub const DARK_BLUE: Self = Self(0x00_20_60);
    /// `7030A0`.
    pub const PURPLE: Self = Self(0x70_30_A0);

    /// A color from its red, green and blue parts.
    #[must_use]
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Self {
        Self((red as u32) << 16 | (green as u32) << 8 | blue as u32)
    }

    /// The color as `0xRRGGBB`.
    #[must_use]
    pub const fn value(self) -> u32 {
        self.0
    }
}

impl fmt::Display for Color {
    /// `RRGGBB`, uppercase, without a hash.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:06X}", self.0)
    }
}

impl FromStr for Color {
    type Err = Error;

    /// `RRGGBB`, `#RRGGBB`, `RGB` or `#RGB`.
    fn from_str(value: &str) -> Result<Self, Error> {
        let digits = value.trim().trim_start_matches('#');
        let invalid = || Error::InvalidOption(format!("`{value}` is not a hex color"));
        if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(invalid());
        }
        match digits.len() {
            6 => u32::from_str_radix(digits, 16).map(Self).map_err(|_| invalid()),
            3 => {
                let expanded: String = digits.chars().flat_map(|c| [c, c]).collect();
                u32::from_str_radix(&expanded, 16).map(Self).map_err(|_| invalid())
            }
            _ => Err(invalid()),
        }
    }
}

/// Horizontal alignment of a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Align {
    /// Left.
    Left,
    /// Right.
    Right,
    /// Centered.
    Center,
    /// Justified.
    Justify,
}

/// Vertical alignment of a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VerticalAlign {
    /// Top.
    Top,
    /// Middle.
    Center,
    /// Bottom.
    Bottom,
    /// Justified.
    Justify,
}

/// The thickness of a border line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BorderWidth {
    /// Thin.
    Thin,
    /// Medium.
    Medium,
    /// Thick.
    Thick,
}

/// The look of a border line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BorderStyle {
    /// No line.
    None,
    /// A solid line.
    Solid,
    /// A dashed line.
    Dashed,
    /// A dotted line.
    Dotted,
    /// A double line.
    Double,
}

/// One side of a [`Border`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BorderSide {
    /// Line color.
    pub color: Color,
    /// Line thickness.
    pub width: BorderWidth,
    /// Line look.
    pub style: BorderStyle,
}

impl BorderSide {
    /// A side with the given color, thickness and look.
    #[must_use]
    pub const fn new(color: Color, width: BorderWidth, style: BorderStyle) -> Self {
        Self { color, width, style }
    }

    /// A thin solid line.
    #[must_use]
    pub const fn thin(color: Color) -> Self {
        Self::new(color, BorderWidth::Thin, BorderStyle::Solid)
    }
}

/// The borders of a cell, per side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Border {
    /// Top side.
    pub top: Option<BorderSide>,
    /// Right side.
    pub right: Option<BorderSide>,
    /// Bottom side.
    pub bottom: Option<BorderSide>,
    /// Left side.
    pub left: Option<BorderSide>,
}

impl Border {
    /// No borders yet.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            top: None,
            right: None,
            bottom: None,
            left: None,
        }
    }

    /// The same line on all four sides.
    #[must_use]
    pub const fn all(side: BorderSide) -> Self {
        Self {
            top: Some(side),
            right: Some(side),
            bottom: Some(side),
            left: Some(side),
        }
    }

    /// Sets the top side.
    #[must_use]
    pub const fn top(mut self, side: BorderSide) -> Self {
        self.top = Some(side);
        self
    }

    /// Sets the right side.
    #[must_use]
    pub const fn right(mut self, side: BorderSide) -> Self {
        self.right = Some(side);
        self
    }

    /// Sets the bottom side.
    #[must_use]
    pub const fn bottom(mut self, side: BorderSide) -> Self {
        self.bottom = Some(side);
        self
    }

    /// Sets the left side.
    #[must_use]
    pub const fn left(mut self, side: BorderSide) -> Self {
        self.left = Some(side);
        self
    }
}

/// The formatting of cells, the counterpart of OpenSpout's `Style`. The methods carry the PHP names in snake case.
///
/// Every field is optional, so styles can be layered: the rows style, then the column style, then the style of the
/// cell itself, each changing only what it sets. Styles apply to xlsx; csv has no styles and ods ignores them.
///
/// ```
/// use laravel_fastexcel::{Color, Style};
///
/// let header = Style::new().font_bold().background_color(Color::YELLOW);
/// ```
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Style {
    pub(crate) bold: Option<bool>,
    pub(crate) italic: Option<bool>,
    pub(crate) underline: Option<bool>,
    pub(crate) strikethrough: Option<bool>,
    pub(crate) font_name: Option<String>,
    pub(crate) font_size: Option<f64>,
    pub(crate) font_color: Option<Color>,
    pub(crate) background_color: Option<Color>,
    pub(crate) wrap_text: Option<bool>,
    pub(crate) shrink_to_fit: Option<bool>,
    pub(crate) alignment: Option<Align>,
    pub(crate) vertical_alignment: Option<VerticalAlign>,
    pub(crate) border: Option<Border>,
    pub(crate) format: Option<String>,
}

impl Style {
    /// An empty style.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Bold text (`setFontBold`).
    #[must_use]
    pub fn font_bold(mut self) -> Self {
        self.bold = Some(true);
        self
    }

    /// Italic text (`setFontItalic`).
    #[must_use]
    pub fn font_italic(mut self) -> Self {
        self.italic = Some(true);
        self
    }

    /// Underlined text (`setFontUnderline`).
    #[must_use]
    pub fn font_underline(mut self) -> Self {
        self.underline = Some(true);
        self
    }

    /// Struck-through text (`setFontStrikethrough`).
    #[must_use]
    pub fn font_strikethrough(mut self) -> Self {
        self.strikethrough = Some(true);
        self
    }

    /// The font name (`setFontName`).
    #[must_use]
    pub fn font_name(mut self, name: impl Into<String>) -> Self {
        self.font_name = Some(name.into());
        self
    }

    /// The font size in points (`setFontSize`).
    #[must_use]
    pub fn font_size(mut self, size: f64) -> Self {
        self.font_size = Some(size);
        self
    }

    /// The text color (`setFontColor`).
    #[must_use]
    pub fn font_color(mut self, color: Color) -> Self {
        self.font_color = Some(color);
        self
    }

    /// The cell background (`setBackgroundColor`).
    #[must_use]
    pub fn background_color(mut self, color: Color) -> Self {
        self.background_color = Some(color);
        self
    }

    /// Wraps long text onto several lines (`setShouldWrapText`).
    #[must_use]
    pub fn wrap_text(mut self) -> Self {
        self.wrap_text = Some(true);
        self
    }

    /// Shrinks text to fit the cell (`setShouldShrinkToFit`).
    #[must_use]
    pub fn shrink_to_fit(mut self) -> Self {
        self.shrink_to_fit = Some(true);
        self
    }

    /// Horizontal alignment (`setCellAlignment`).
    #[must_use]
    pub fn cell_alignment(mut self, alignment: Align) -> Self {
        self.alignment = Some(alignment);
        self
    }

    /// Vertical alignment (`setCellVerticalAlignment`).
    #[must_use]
    pub fn cell_vertical_alignment(mut self, alignment: VerticalAlign) -> Self {
        self.vertical_alignment = Some(alignment);
        self
    }

    /// Borders (`setBorder`).
    #[must_use]
    pub fn border(mut self, border: Border) -> Self {
        self.border = Some(border);
        self
    }

    /// A number or date format code such as `0.00` or `yyyy-mm-dd` (`setFormat`).
    #[must_use]
    pub fn format(mut self, format: impl Into<String>) -> Self {
        self.format = Some(format.into());
        self
    }

    /// Whether no property is set.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Layers `over` on top of this style: every property `over` sets replaces the one here.
    #[must_use]
    pub fn merge(&self, over: &Self) -> Self {
        macro_rules! pick {
            ($field:ident) => {
                over.$field.clone().or_else(|| self.$field.clone())
            };
        }
        Self {
            bold: pick!(bold),
            italic: pick!(italic),
            underline: pick!(underline),
            strikethrough: pick!(strikethrough),
            font_name: pick!(font_name),
            font_size: pick!(font_size),
            font_color: pick!(font_color),
            background_color: pick!(background_color),
            wrap_text: pick!(wrap_text),
            shrink_to_fit: pick!(shrink_to_fit),
            alignment: pick!(alignment),
            vertical_alignment: pick!(vertical_alignment),
            border: pick!(border),
            format: pick!(format),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_parse_from_hex() {
        assert_eq!("EDEDED".parse::<Color>().unwrap(), Color::rgb(0xED, 0xED, 0xED));
        assert_eq!("#ffff00".parse::<Color>().unwrap(), Color::YELLOW);
        assert_eq!("#f00".parse::<Color>().unwrap(), Color::RED);
        for bad in ["", "#12345", "GGGGGG", "1234567"] {
            assert!(bad.parse::<Color>().is_err(), "{bad}");
        }
        assert_eq!(Color::rgb(1, 2, 3).to_string(), "010203");
    }

    #[test]
    fn styles_layer_property_by_property() {
        let base = Style::new().font_bold().font_size(12.0).background_color(Color::YELLOW);
        let over = Style::new().font_size(20.0).font_italic();
        let merged = base.merge(&over);

        assert_eq!(merged.bold, Some(true));
        assert_eq!(merged.italic, Some(true));
        assert_eq!(merged.font_size, Some(20.0));
        assert_eq!(merged.background_color, Some(Color::YELLOW));
        assert!(Style::new().is_empty() && !merged.is_empty());
    }
}
