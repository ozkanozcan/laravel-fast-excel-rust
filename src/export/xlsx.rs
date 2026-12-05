use std::io::Write;

use rust_xlsxwriter::{
    Color, ExcelDateTime, Format, FormatAlign, FormatBorder, FormatUnderline, Formula, Workbook, XlsxError,
};

use super::{Backend, CellValue, Prepared};
use crate::error::Result;
use crate::options::Options;
use crate::style::{Align, Border, BorderSide, BorderStyle, BorderWidth, Style, VerticalAlign};
use crate::value::DateTime;

const DATE_FORMAT: &str = "yyyy-mm-dd";
const DATE_TIME_FORMAT: &str = "yyyy-mm-dd hh:mm:ss";
const FORMAT_CACHE_LIMIT: usize = 64;

pub(crate) struct XlsxBackend<'w> {
    workbook: Workbook,
    out: Option<Box<dyn Write + Send + 'w>>,
    sheets: usize,
    row: u32,
    right_to_left: bool,
    formats: Vec<(Option<Style>, Option<bool>, Format)>,
}

impl<'w> XlsxBackend<'w> {
    pub(crate) fn new(options: &Options, out: Box<dyn Write + Send + 'w>) -> Self {
        Self {
            workbook: Workbook::new(),
            out: Some(out),
            sheets: 0,
            row: 0,
            right_to_left: options.right_to_left,
            formats: Vec::new(),
        }
    }

    /// The cell format for a style. `date` is `Some(date_only)` for date cells, which need a number format unless the
    /// style sets one.
    fn format(&mut self, style: Option<&Style>, date: Option<bool>) -> Option<Format> {
        if style.is_none() && date.is_none() {
            return None;
        }
        if let Some((_, _, format)) = self
            .formats
            .iter()
            .find(|(cached_style, cached_date, _)| cached_style.as_ref() == style && *cached_date == date)
        {
            return Some(format.clone());
        }
        let default_number_format = date.map(|date_only| if date_only { DATE_FORMAT } else { DATE_TIME_FORMAT });
        let format = to_format(style, default_number_format);
        if self.formats.len() < FORMAT_CACHE_LIMIT {
            self.formats.push((style.cloned(), date, format.clone()));
        }

        Some(format)
    }
}

impl Backend for XlsxBackend<'_> {
    fn start_sheet(&mut self, name: &str, _widths: &[Option<f64>]) -> Result<()> {
        let worksheet = self.workbook.add_worksheet_with_constant_memory()?;
        worksheet.set_name(name)?;
        if self.right_to_left {
            worksheet.set_right_to_left(true);
        }
        self.sheets += 1;
        self.row = 0;

        Ok(())
    }

    fn write_row(&mut self, cells: &[Prepared]) -> Result<()> {
        let row = self.row;
        // Formats are resolved first: they need `&mut self`, the worksheet borrow comes after.
        let formats: Vec<Option<Format>> = cells
            .iter()
            .map(|cell| {
                let date = match &cell.value {
                    CellValue::DateTime(value) => Some(value.is_date()),
                    _ => None,
                };
                self.format(cell.style.as_ref(), date)
            })
            .collect();
        let worksheet = self.workbook.worksheet_from_index(self.sheets - 1)?;

        for (index, (cell, format)) in cells.iter().zip(&formats).enumerate() {
            let column = u16::try_from(index).map_err(|_| XlsxError::RowColumnLimitError)?;
            match (&cell.value, format) {
                (CellValue::Empty, Some(format)) => {
                    worksheet.write_blank(row, column, format)?;
                }
                (CellValue::Empty, None) => {}
                (CellValue::Text(text), Some(format)) => {
                    worksheet.write_string_with_format(row, column, text, format)?;
                }
                (CellValue::Text(text), None) => {
                    worksheet.write_string(row, column, text)?;
                }
                (CellValue::Int(number), Some(format)) => {
                    worksheet.write_number_with_format(row, column, *number as f64, format)?;
                }
                (CellValue::Int(number), None) => {
                    worksheet.write_number(row, column, *number as f64)?;
                }
                (CellValue::Float(number), Some(format)) => {
                    worksheet.write_number_with_format(row, column, *number, format)?;
                }
                (CellValue::Float(number), None) => {
                    worksheet.write_number(row, column, *number)?;
                }
                (CellValue::Bool(flag), Some(format)) => {
                    worksheet.write_boolean_with_format(row, column, *flag, format)?;
                }
                (CellValue::Bool(flag), None) => {
                    worksheet.write_boolean(row, column, *flag)?;
                }
                (CellValue::Formula(formula), Some(format)) => {
                    worksheet.write_formula_with_format(row, column, Formula::new(formula), format)?;
                }
                (CellValue::Formula(formula), None) => {
                    worksheet.write_formula(row, column, Formula::new(formula))?;
                }
                (CellValue::DateTime(value), format) => match excel_date(*value) {
                    Some(date) => {
                        let format = format.as_ref().expect("a date cell always has a format");
                        worksheet.write_datetime_with_format(row, column, &date, format)?;
                    }
                    // Outside Excel's date range (before 1900): keep the information as text.
                    None => {
                        worksheet.write_string(row, column, value.to_string())?;
                    }
                },
            }
        }
        self.row += 1;

        Ok(())
    }

    fn end_sheet(&mut self, widths: &[Option<f64>]) -> Result<()> {
        let worksheet = self.workbook.worksheet_from_index(self.sheets - 1)?;
        for (index, width) in widths.iter().enumerate() {
            if let Some(width) = width {
                let column = u16::try_from(index).map_err(|_| XlsxError::RowColumnLimitError)?;
                worksheet.set_column_width(column, width.clamp(0.0, 255.0))?;
            }
        }

        Ok(())
    }

    fn finish(&mut self) -> Result<()> {
        let out = self.out.take().expect("finish is called once");
        self.workbook.save_to_writer(out)?;

        Ok(())
    }
}

fn excel_date(value: DateTime) -> Option<ExcelDateTime> {
    ExcelDateTime::from_ymd(value.year, value.month, value.day)
        .ok()?
        .and_hms_milli(u16::from(value.hour), value.minute, value.second, value.millisecond)
        .ok()
}

fn to_format(style: Option<&Style>, default_number_format: Option<&str>) -> Format {
    let mut format = Format::new();
    if let Some(number_format) = default_number_format {
        format = format.set_num_format(number_format);
    }
    let Some(style) = style else { return format };

    if style.bold == Some(true) {
        format = format.set_bold();
    }
    if style.italic == Some(true) {
        format = format.set_italic();
    }
    if style.underline == Some(true) {
        format = format.set_underline(FormatUnderline::Single);
    }
    if style.strikethrough == Some(true) {
        format = format.set_font_strikethrough();
    }
    if let Some(name) = &style.font_name {
        format = format.set_font_name(name);
    }
    if let Some(size) = style.font_size {
        format = format.set_font_size(size);
    }
    if let Some(color) = style.font_color {
        format = format.set_font_color(Color::RGB(color.value()));
    }
    if let Some(color) = style.background_color {
        format = format.set_background_color(Color::RGB(color.value()));
    }
    if style.wrap_text == Some(true) {
        format = format.set_text_wrap();
    }
    if style.shrink_to_fit == Some(true) {
        format = format.set_shrink();
    }
    if let Some(alignment) = style.alignment {
        format = format.set_align(match alignment {
            Align::Left => FormatAlign::Left,
            Align::Right => FormatAlign::Right,
            Align::Center => FormatAlign::Center,
            Align::Justify => FormatAlign::Justify,
        });
    }
    if let Some(alignment) = style.vertical_alignment {
        format = format.set_align(match alignment {
            VerticalAlign::Top => FormatAlign::Top,
            VerticalAlign::Center => FormatAlign::VerticalCenter,
            VerticalAlign::Bottom => FormatAlign::Bottom,
            VerticalAlign::Justify => FormatAlign::VerticalJustify,
        });
    }
    if let Some(number_format) = &style.format {
        format = format.set_num_format(number_format);
    }
    if let Some(border) = &style.border {
        format = apply_border(format, border);
    }

    format
}

fn apply_border(mut format: Format, border: &Border) -> Format {
    if let Some(side) = border.top {
        format = format
            .set_border_top(border_line(side))
            .set_border_top_color(Color::RGB(side.color.value()));
    }
    if let Some(side) = border.right {
        format = format
            .set_border_right(border_line(side))
            .set_border_right_color(Color::RGB(side.color.value()));
    }
    if let Some(side) = border.bottom {
        format = format
            .set_border_bottom(border_line(side))
            .set_border_bottom_color(Color::RGB(side.color.value()));
    }
    if let Some(side) = border.left {
        format = format
            .set_border_left(border_line(side))
            .set_border_left_color(Color::RGB(side.color.value()));
    }

    format
}

fn border_line(side: BorderSide) -> FormatBorder {
    match (side.style, side.width) {
        (BorderStyle::None, _) => FormatBorder::None,
        (BorderStyle::Solid, BorderWidth::Thin) => FormatBorder::Thin,
        (BorderStyle::Solid, BorderWidth::Medium) => FormatBorder::Medium,
        (BorderStyle::Solid, BorderWidth::Thick) => FormatBorder::Thick,
        (BorderStyle::Dashed, BorderWidth::Thin) => FormatBorder::Dashed,
        (BorderStyle::Dashed, _) => FormatBorder::MediumDashed,
        (BorderStyle::Dotted, _) => FormatBorder::Dotted,
        (BorderStyle::Double, _) => FormatBorder::Double,
    }
}
