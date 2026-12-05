//! The csv dialect: delimiter, enclosure, charsets, byte order mark and quoting.

mod common;

use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use common::texts;
use laravel_fastexcel::{Error, FastExcel, Format, Input, Row, Sheet, row};

fn csv(excel: FastExcel) -> Vec<u8> {
    excel.export_to_vec(Format::Csv).unwrap()
}

fn read(bytes: &[u8], excel: FastExcel) -> Vec<Row> {
    excel.import(Input::bytes(bytes.to_vec()).format(Format::Csv)).unwrap()
}

#[test]
fn the_default_dialect_is_comma_double_quote_and_a_utf8_bom() {
    let bytes = csv(FastExcel::new().data(vec![row! { "a" => 1, "b" => "x" }]));

    assert_eq!(bytes, b"\xEF\xBB\xBFa,b\n1,x\n");
}

#[test]
fn the_bom_can_be_switched_off_and_is_stripped_when_reading() {
    let without = csv(FastExcel::new()
        .configure_csv(',', '"', "UTF-8", false)
        .data(vec![row! { "a" => 1 }]));
    assert_eq!(without, b"a\n1\n");

    let with = csv(FastExcel::new().data(vec![row! { "a" => 1 }]));
    let rows = read(&with, FastExcel::new());
    assert_eq!(rows[0].keys(), ["a"], "the BOM is not part of the first header");
}

#[test]
fn a_custom_delimiter_and_enclosure_round_trip() {
    let rows = vec![row! { "name" => "Doe; Jane", "note" => "says #hi#", "plain" => "x" }];
    let excel = || FastExcel::new().configure_csv(';', '#', "UTF-8", false);
    let bytes = csv(excel().data(rows));

    assert_eq!(
        String::from_utf8(bytes.clone()).unwrap(),
        "name;note;plain\n#Doe; Jane#;#says ##hi###;x\n"
    );

    let back = read(&bytes, excel());
    assert_eq!(back[0].string("name"), "Doe; Jane");
    assert_eq!(back[0].string("note"), "says #hi#");
}

#[test]
fn fields_with_commas_quotes_and_line_breaks_are_enclosed() {
    let rows =
        vec![row! { "a" => "x,y", "b" => "say \"hi\"", "c" => "line1\nline2", "d" => "cr\r\nlf", "e" => "  spaced  " }];
    let bytes = csv(FastExcel::new().configure_csv(',', '"', "UTF-8", false).data(rows));
    let text = String::from_utf8(bytes.clone()).unwrap();

    assert_eq!(
        text,
        "a,b,c,d,e\n\"x,y\",\"say \"\"hi\"\"\",\"line1\nline2\",\"cr\r\nlf\",  spaced  \n"
    );

    let back = read(&bytes, FastExcel::new());
    assert_eq!(back[0].string("a"), "x,y");
    assert_eq!(back[0].string("b"), "say \"hi\"");
    assert_eq!(back[0].string("c"), "line1\nline2");
    assert_eq!(back[0].string("d"), "cr\r\nlf");
    assert_eq!(back[0].string("e"), "  spaced  ");
}

#[test]
fn a_single_empty_column_is_not_written_as_a_blank_line() {
    let bytes = csv(FastExcel::new()
        .configure_csv(',', '"', "UTF-8", false)
        .without_headers()
        .data(vec![row![""], row!["x"]]));

    assert_eq!(bytes, b"\"\"\nx\n");
}

#[test]
fn turkish_text_in_windows_1254_and_iso_8859_9() {
    let rows = || vec![row! { "ad" => "Şükrü İğdır çiğ" }];
    for label in ["windows-1254", "ISO-8859-9", "iso-8859-9", "latin5"] {
        let bytes = csv(FastExcel::new().configure_csv(',', '"', label, true).data(rows()));

        // No BOM for a legacy charset, and the bytes are single byte Turkish letters.
        assert!(bytes.starts_with(b"ad\n"), "{label}");
        assert_eq!(&bytes[3..], b"\xDE\xFCkr\xFC \xDD\xF0d\xFDr \xE7i\xF0\n", "{label}");

        let back = read(&bytes, FastExcel::new().configure_csv(',', '"', label, true));
        assert_eq!(back[0].string("ad"), "Şükrü İğdır çiğ", "{label}");
    }
}

#[test]
fn chinese_text_in_gbk_round_trips() {
    let bytes = csv(FastExcel::new()
        .configure_csv(';', '#', "gbk", true)
        .data(vec![row! { "name" => "你好;世界" }]));

    assert!(!bytes.starts_with(b"\xEF\xBB\xBF"));
    let back = read(&bytes, FastExcel::new().configure_csv(';', '#', "gbk", true));
    assert_eq!(back[0].string("name"), "你好;世界");
}

#[test]
fn characters_a_charset_cannot_hold_become_question_marks() {
    let bytes = csv(FastExcel::new()
        .configure_csv(',', '"', "ISO-8859-1", true)
        .without_headers()
        .data(vec![row!["café 😀 日本"]]));

    assert_eq!(bytes, b"caf\xE9 ? ??\n");
}

#[test]
fn utf16_can_be_read_but_not_written() {
    let mut utf16le = vec![0xFF, 0xFE];
    for unit in "a,b\nÜ,2\n".encode_utf16() {
        utf16le.extend_from_slice(&unit.to_le_bytes());
    }
    let rows = read(&utf16le, FastExcel::new());
    assert_eq!(texts(&rows), [["Ü", "2"]]);

    let error = FastExcel::new()
        .configure_csv(',', '"', "utf-16le", false)
        .data(vec![row! { "a" => 1 }])
        .export_to_vec(Format::Csv);
    assert!(matches!(error, Err(Error::Encoding(_))));
}

#[test]
fn a_bom_overrides_the_configured_charset_when_reading() {
    let mut bytes = b"\xEF\xBB\xBF".to_vec();
    bytes.extend_from_slice("ad\nŞ\n".as_bytes());
    let rows = read(&bytes, FastExcel::new().configure_csv(',', '"', "windows-1254", true));

    assert_eq!(rows[0].string("ad"), "Ş");
}

#[test]
fn windows_line_endings_and_a_missing_final_newline_are_read() {
    let rows = read(b"a,b\r\n1,2\r\n3,4", FastExcel::new());

    assert_eq!(texts(&rows), [["1", "2"], ["3", "4"]]);
}

#[test]
fn ragged_records_are_accepted() {
    let rows = read(b"a,b,c\n1\n1,2,3,4\n", FastExcel::new());

    assert_eq!(rows[0].len(), 3, "padded to the header");
    assert_eq!(rows[1].len(), 3, "cut to the header");
}

#[test]
fn empty_fields_are_null() {
    let rows = read(b"a,b,c\n1,,3\n", FastExcel::new());

    assert!(rows[0].get("b").unwrap().is_null());
    assert_eq!(rows[0].string("b"), "");
}

#[test]
fn booleans_are_written_the_way_php_writes_them() {
    let bytes = csv(FastExcel::new()
        .configure_csv(',', '"', "UTF-8", false)
        .without_headers()
        .data(vec![row![true, false, 1.5, -3]]));

    assert_eq!(bytes, b"1,,1.5,-3\n");
}

#[test]
fn invalid_dialects_are_rejected() {
    for (delimiter, enclosure, charset) in [
        (',', ',', "UTF-8"),
        ('é', '"', "UTF-8"),
        ('\n', '"', "UTF-8"),
        (',', '\r', "UTF-8"),
        (',', '"', "klingon"),
    ] {
        let result = FastExcel::new()
            .configure_csv(delimiter, enclosure, charset, true)
            .data(vec![row! { "a" => 1 }])
            .export_to_vec(Format::Csv);

        assert!(
            matches!(result, Err(Error::InvalidOption(_) | Error::Encoding(_))),
            "{delimiter:?} {enclosure:?} {charset}"
        );
        let imported = FastExcel::new()
            .configure_csv(delimiter, enclosure, charset, true)
            .import(Input::bytes(b"a\n1\n".to_vec()).format(Format::Csv));
        assert!(imported.is_err());
    }
}

#[test]
fn csv_streams_into_a_writer_without_seek() {
    #[derive(Clone, Default)]
    struct Shared(Arc<Mutex<Vec<u8>>>);

    impl Write for Shared {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let sink = Shared::default();
    let observed = sink.clone();
    // The source checks that what was pulled so far has already reached the writer: nothing is buffered up.
    let rows = (0..1_000).map(move |n| {
        if n == 500 {
            assert!(
                observed.0.lock().unwrap().len() > 3_000,
                "rows are written as they are read"
            );
        }
        row! { "n" => n, "text" => "lorem ipsum" }
    });
    FastExcel::new()
        .data(Sheet::new(rows))
        .export_csv_to(sink.clone())
        .unwrap();

    let text = String::from_utf8(sink.0.lock().unwrap().clone()).unwrap();
    assert_eq!(text.lines().count(), 1_001);
    assert!(text.ends_with("999,lorem ipsum\n"));
}

#[test]
fn the_csv_push_writer_writes_rows_as_they_come() {
    let mut out = Vec::new();
    {
        let mut writer = FastExcel::new()
            .configure_csv(',', '"', "UTF-8", false)
            .csv_exporter(&mut out)
            .unwrap();
        writer.write_row(row! { "a" => 1 }).unwrap();
        writer.write_row(row! { "a" => 2 }).unwrap();
        writer.finish().unwrap();
    }

    assert_eq!(out, b"a\n1\n2\n");
}
