use std::fmt::Write as _;
use std::io::Write;

use zip::CompressionMethod;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::{Backend, CellValue, Prepared, SeekWrite};
use crate::error::Result;
use crate::options::Options;
use crate::value::DateTime;

const MIMETYPE: &str = "application/vnd.oasis.opendocument.spreadsheet";

const NAMESPACES: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" \
xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\" \
xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\"";

/// Centimeters per character of column width, close to what LibreOffice shows for the default font.
const CM_PER_CHARACTER: f64 = 0.19;

pub(crate) struct OdsBackend<'w> {
    zip: Option<ZipWriter<Box<dyn SeekWrite + 'w>>>,
    /// The distinct explicit column widths; the column style `co{n}` is the n-th.
    width_styles: Vec<f64>,
    in_table: bool,
    buffer: String,
}

impl<'w> OdsBackend<'w> {
    pub(crate) fn new(options: &Options, out: Box<dyn SeekWrite + 'w>) -> Result<Self> {
        let mut zip = ZipWriter::new(out);
        // The mimetype entry comes first and is stored, so readers can sniff the file type.
        zip.start_file(
            "mimetype",
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )?;
        zip.write_all(MIMETYPE.as_bytes())?;
        zip.start_file(
            "content.xml",
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
        )?;

        let mut width_styles: Vec<f64> = Vec::new();
        for width in super::explicit_widths(options).into_iter().flatten() {
            if !width_styles.contains(&width) {
                width_styles.push(width);
            }
        }
        let mut backend = Self {
            zip: Some(zip),
            width_styles,
            in_table: false,
            buffer: String::new(),
        };
        backend.write_header()?;

        Ok(backend)
    }

    fn zip(&mut self) -> &mut ZipWriter<Box<dyn SeekWrite + 'w>> {
        self.zip.as_mut().expect("the archive is open until finish")
    }

    fn write_header(&mut self) -> Result<()> {
        let mut head = String::new();
        let _ = write!(
            head,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-content {NAMESPACES} office:version=\"1.2\">\n<office:automatic-styles>\n"
        );
        head.push_str(concat!(
            "<number:date-style style:name=\"NDate\"><number:year number:style=\"long\"/><number:text>-</number:text>",
            "<number:month number:style=\"long\"/><number:text>-</number:text><number:day number:style=\"long\"/></number:date-style>\n",
            "<number:date-style style:name=\"NDateTime\"><number:year number:style=\"long\"/><number:text>-</number:text>",
            "<number:month number:style=\"long\"/><number:text>-</number:text><number:day number:style=\"long\"/>",
            "<number:text> </number:text><number:hours number:style=\"long\"/><number:text>:</number:text>",
            "<number:minutes number:style=\"long\"/><number:text>:</number:text><number:seconds number:style=\"long\"/></number:date-style>\n",
            "<style:style style:name=\"ceDate\" style:family=\"table-cell\" style:data-style-name=\"NDate\"/>\n",
            "<style:style style:name=\"ceDateTime\" style:family=\"table-cell\" style:data-style-name=\"NDateTime\"/>\n",
        ));
        for (index, width) in self.width_styles.iter().enumerate() {
            let _ = writeln!(
                head,
                "<style:style style:name=\"co{index}\" style:family=\"table-column\"><style:table-column-properties style:column-width=\"{:.3}cm\"/></style:style>",
                width * CM_PER_CHARACTER
            );
        }
        head.push_str("</office:automatic-styles>\n<office:body><office:spreadsheet>\n");
        self.zip().write_all(head.as_bytes())?;

        Ok(())
    }

    fn close_table(&mut self) -> Result<()> {
        if self.in_table {
            self.zip().write_all(b"</table:table>\n")?;
            self.in_table = false;
        }

        Ok(())
    }
}

impl Backend for OdsBackend<'_> {
    fn start_sheet(&mut self, name: &str, widths: &[Option<f64>]) -> Result<()> {
        self.close_table()?;
        let mut head = String::new();
        let _ = writeln!(head, "<table:table table:name=\"{}\">", escape_attribute(name));
        // One column definition per run of equal widths.
        let mut index = 0;
        while index < widths.len() {
            let width = widths[index];
            let mut end = index;
            while end < widths.len() && widths[end] == width {
                end += 1;
            }
            let style = width
                .and_then(|width| self.width_styles.iter().position(|known| *known == width))
                .map(|position| format!(" table:style-name=\"co{position}\""))
                .unwrap_or_default();
            let _ = writeln!(
                head,
                "<table:table-column{style} table:number-columns-repeated=\"{}\"/>",
                end - index
            );
            index = end;
        }
        if widths.is_empty() {
            head.push_str("<table:table-column/>\n");
        }
        self.zip().write_all(head.as_bytes())?;
        self.in_table = true;

        Ok(())
    }

    fn write_row(&mut self, cells: &[Prepared]) -> Result<()> {
        let mut buffer = std::mem::take(&mut self.buffer);
        buffer.clear();
        buffer.push_str("<table:table-row>");
        for cell in cells {
            write_cell(&mut buffer, &cell.value);
        }
        buffer.push_str("</table:table-row>\n");
        let written = self.zip().write_all(buffer.as_bytes());
        self.buffer = buffer;

        Ok(written?)
    }

    fn end_sheet(&mut self, _widths: &[Option<f64>]) -> Result<()> {
        self.close_table()
    }

    fn finish(&mut self) -> Result<()> {
        self.close_table()?;
        self.zip()
            .write_all(b"</office:spreadsheet></office:body>\n</office:document-content>\n")?;

        let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        self.zip().start_file("styles.xml", deflated)?;
        self.zip().write_all(
            format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-styles {NAMESPACES} office:version=\"1.2\"/>\n")
                .as_bytes(),
        )?;
        self.zip().start_file("META-INF/manifest.xml", deflated)?;
        self.zip().write_all(
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.2\">\n\
<manifest:file-entry manifest:full-path=\"/\" manifest:version=\"1.2\" manifest:media-type=\"{MIMETYPE}\"/>\n\
<manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/>\n\
<manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/>\n\
</manifest:manifest>\n"
            )
            .as_bytes(),
        )?;
        self.zip.take().expect("finish is called once").finish()?;

        Ok(())
    }
}

fn write_cell(out: &mut String, value: &CellValue) {
    match value {
        CellValue::Empty => out.push_str("<table:table-cell/>"),
        CellValue::Text(text) => {
            out.push_str("<table:table-cell office:value-type=\"string\">");
            write_text(out, text);
            out.push_str("</table:table-cell>");
        }
        CellValue::Int(number) => {
            let _ = write!(
                out,
                "<table:table-cell office:value-type=\"float\" office:value=\"{number}\"><text:p>{number}</text:p></table:table-cell>"
            );
        }
        CellValue::Float(number) => {
            let _ = write!(
                out,
                "<table:table-cell office:value-type=\"float\" office:value=\"{number}\"><text:p>{number}</text:p></table:table-cell>"
            );
        }
        CellValue::Bool(flag) => {
            let text = if *flag { "TRUE" } else { "FALSE" };
            let _ = write!(
                out,
                "<table:table-cell office:value-type=\"boolean\" office:boolean-value=\"{flag}\"><text:p>{text}</text:p></table:table-cell>"
            );
        }
        CellValue::DateTime(value) => write_date(out, *value),
        CellValue::Formula(formula) => {
            let _ = write!(
                out,
                "<table:table-cell table:formula=\"of:={}\"/>",
                escape_attribute(formula)
            );
        }
    }
}

fn write_date(out: &mut String, value: DateTime) {
    let (style, iso) = if value.is_date() {
        (
            "ceDate",
            format!("{:04}-{:02}-{:02}", value.year, value.month, value.day),
        )
    } else {
        (
            "ceDateTime",
            format!(
                "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
                value.year, value.month, value.day, value.hour, value.minute, value.second
            ),
        )
    };
    let _ = write!(
        out,
        "<table:table-cell table:style-name=\"{style}\" office:value-type=\"date\" office:date-value=\"{iso}\"><text:p>{value}</text:p></table:table-cell>"
    );
}

/// Writes text as `text:p` paragraphs: one per line, runs of spaces and tabs as their own elements.
fn write_text(out: &mut String, text: &str) {
    for line in text.split('\n') {
        out.push_str("<text:p>");
        let line = line.strip_suffix('\r').unwrap_or(line);
        let mut spaces = 0usize;
        let mut at_start = true;
        for character in line.chars() {
            if character == ' ' {
                spaces += 1;
                continue;
            }
            flush_spaces(out, &mut spaces, at_start, false);
            at_start = false;
            match character {
                '\t' => out.push_str("<text:tab/>"),
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                character if is_xml_char(character) => out.push(character),
                _ => {}
            }
        }
        flush_spaces(out, &mut spaces, at_start, true);
        out.push_str("</text:p>");
    }
}

/// A single space inside text is a plain space; a leading run, a trailing run or two or more spaces use `text:s`.
fn flush_spaces(out: &mut String, spaces: &mut usize, at_start: bool, at_end: bool) {
    match *spaces {
        0 => {}
        1 if !at_start && !at_end => out.push(' '),
        count => {
            let _ = write!(out, "<text:s text:c=\"{count}\"/>");
        }
    }
    *spaces = 0;
}

fn escape_attribute(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\t' => out.push_str("&#9;"),
            character if is_xml_char(character) => out.push(character),
            _ => {}
        }
    }

    out
}

/// Characters XML 1.0 allows; control characters in cell text are dropped.
fn is_xml_char(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}')
}
