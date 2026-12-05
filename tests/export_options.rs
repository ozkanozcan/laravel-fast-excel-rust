//! Export options: styles, hidden columns, value formats, widths, transpose, sheets and the push writer.

mod common;

use common::{export, import, texts, zip_entry};
use laravel_fastexcel::{
    Align, Border, BorderSide, Cell, Color, Error, FastExcel, Format, Row, Sheet, SheetCollection, Style, Value,
    ValueFormat, row,
};

fn users() -> Vec<Row> {
    vec![
        row! { "id" => 1, "name" => "Jane", "phone" => 660_123_456_i64 },
        row! { "id" => 2, "name" => "John", "phone" => 770_000_001_i64 },
    ]
}

#[test]
fn the_header_row_comes_from_the_keys_of_the_first_row() {
    let csv = export(
        FastExcel::new().data(users()).configure_csv(',', '"', "UTF-8", false),
        Format::Csv,
    );

    assert_eq!(
        String::from_utf8(csv).unwrap(),
        "id,name,phone\n1,Jane,660123456\n2,John,770000001\n"
    );
}

#[test]
fn without_headers_writes_data_only() {
    let csv = export(
        FastExcel::new()
            .without_headers()
            .data(users())
            .configure_csv(',', '"', "UTF-8", false),
        Format::Csv,
    );

    assert_eq!(String::from_utf8(csv).unwrap(), "1,Jane,660123456\n2,John,770000001\n");
}

#[test]
fn positional_rows_have_no_header() {
    let csv = export(
        FastExcel::new()
            .data(vec![row![1, "a"], row![2, "b"]])
            .configure_csv(',', '"', "UTF-8", false),
        Format::Csv,
    );

    assert_eq!(String::from_utf8(csv).unwrap(), "1,a\n2,b\n");
}

#[test]
fn hidden_columns_are_left_out_of_header_and_rows() {
    let rows = vec![row! { "Name" => "Jane", "_role" => "admin", "Email" => "j@x.com" }];
    let xlsx = export(FastExcel::new().hide_columns().data(rows), Format::Xlsx);
    let back = import(xlsx, Format::Xlsx);

    assert_eq!(back[0].keys(), ["Name", "Email"]);
    assert_eq!(texts(&back), [["Jane", "j@x.com"]]);
}

#[test]
fn hidden_columns_accept_another_prefix_and_are_opt_in() {
    let rows = || vec![row! { "Name" => "Jane", "tmp_x" => 1, "_keep" => 2 }];

    let with_prefix = import(
        export(
            FastExcel::new().hide_columns_prefixed_with("tmp_").data(rows()),
            Format::Xlsx,
        ),
        Format::Xlsx,
    );
    assert_eq!(with_prefix[0].keys(), ["Name", "_keep"]);

    let without = import(export(FastExcel::new().data(rows()), Format::Xlsx), Format::Xlsx);
    assert_eq!(without[0].keys(), ["Name", "tmp_x", "_keep"]);
}

#[test]
fn string_values_keep_leading_zeros_and_column_formats_override_it() {
    let rows = vec![row! { "id" => 7, "phone" => "0660123456", "zip" => 1234 }];
    let xlsx = export(
        FastExcel::new()
            .string_values()
            .set_column_format([("id", ValueFormat::Number), ("phone", ValueFormat::String)])
            .data(rows),
        Format::Xlsx,
    );
    let back = import(xlsx, Format::Xlsx);

    assert_eq!(
        back[0].get("id"),
        Some(&Value::Int(7)),
        "forced back to a number by the column format"
    );
    assert_eq!(back[0].get("phone"), Some(&Value::String("0660123456".into())));
    assert_eq!(
        back[0].get("zip"),
        Some(&Value::String("1234".into())),
        "text by default with string_values"
    );
}

#[test]
fn the_number_column_format_turns_numeric_text_into_numbers() {
    let rows = vec![row! { "qty" => "12", "price" => "9.5", "note" => "n/a" }];
    let xlsx = export(
        FastExcel::new()
            .set_column_format([
                ("qty", ValueFormat::Number),
                ("price", ValueFormat::Number),
                ("note", ValueFormat::Number),
            ])
            .data(rows),
        Format::Xlsx,
    );
    let back = import(xlsx, Format::Xlsx);

    assert_eq!(back[0].get("qty"), Some(&Value::Int(12)));
    assert_eq!(back[0].get("price"), Some(&Value::Float(9.5)));
    assert_eq!(back[0].get("note"), Some(&Value::String("n/a".into())));
}

#[test]
fn text_starting_with_equals_is_a_formula_unless_escaped() {
    let rows = || vec![row! { "calc" => "=1+2" }];

    let live = export(FastExcel::new().data(rows()), Format::Xlsx);
    assert!(zip_entry(&live, "xl/worksheets/sheet1.xml").contains("<f>1+2</f>"));

    let escaped = export(FastExcel::new().escape_formulas().data(rows()), Format::Xlsx);
    let sheet = zip_entry(&escaped, "xl/worksheets/sheet1.xml");
    assert!(!sheet.contains("<f>"), "{sheet}");
    assert_eq!(import(escaped, Format::Xlsx)[0].string("calc"), "=1+2");
}

#[test]
fn explicit_formula_cells_stay_formulas_when_escaping() {
    let rows = vec![row! { "a" => 1, "sum" => Cell::formula("SUM(A2:A2)") }];
    let xlsx = export(FastExcel::new().escape_formulas().data(rows), Format::Xlsx);

    assert!(zip_entry(&xlsx, "xl/worksheets/sheet1.xml").contains("<f>SUM(A2:A2)</f>"));
}

#[test]
fn ods_formulas_use_the_openformula_namespace() {
    let ods = export(FastExcel::new().data(vec![row! { "calc" => "=1+2" }]), Format::Ods);

    assert!(zip_entry(&ods, "content.xml").contains("table:formula=\"of:=1+2\""));
}

#[test]
fn header_and_rows_styles_are_written_to_xlsx() {
    let xlsx = export(
        FastExcel::new()
            .header_style(Style::new().font_bold().background_color(Color::YELLOW))
            .rows_style(
                Style::new()
                    .font_size(15.0)
                    .wrap_text()
                    .background_color("EDEDED".parse().unwrap()),
            )
            .data(users()),
        Format::Xlsx,
    );
    let styles = zip_entry(&xlsx, "xl/styles.xml");

    assert!(styles.contains("<b/>"), "bold font: {styles}");
    assert!(styles.contains("FFFFFF00"), "yellow fill: {styles}");
    assert!(styles.contains("FFEDEDED"), "grey fill: {styles}");
    assert!(styles.contains("<sz val=\"15\"/>"), "font size: {styles}");
    assert!(styles.contains("wrapText=\"1\""), "wrap: {styles}");
}

#[test]
fn header_and_column_styles_apply_per_column_position() {
    let xlsx = export(
        FastExcel::new()
            .set_header_column_styles([
                (0, Style::new().background_color(Color::YELLOW)),
                (1, Style::new().font_color(Color::BLUE)),
            ])
            .set_column_styles([(2, Style::new().format("0.00").cell_alignment(Align::Right))])
            .data(users()),
        Format::Xlsx,
    );
    let styles = zip_entry(&xlsx, "xl/styles.xml");

    assert!(styles.contains("FFFFFF00"));
    assert!(styles.contains("FF0070C0"), "blue font: {styles}");
    assert!(styles.contains("numFmtId=\"2\"") || styles.contains("0.00"), "{styles}");
    assert!(styles.contains("horizontal=\"right\""), "{styles}");
}

#[test]
fn a_cell_style_is_layered_over_the_rows_style() {
    let rows = vec![row! {
        "name" => Cell::styled("Jane", Style::new().font_bold()),
        "note" => "plain",
    }];
    let xlsx = export(
        FastExcel::new().rows_style(Style::new().font_italic()).data(rows),
        Format::Xlsx,
    );
    let styles = zip_entry(&xlsx, "xl/styles.xml");

    assert!(styles.contains("<b/>") && styles.contains("<i/>"), "{styles}");
    assert_eq!(import(xlsx, Format::Xlsx)[0].string("name"), "Jane");
}

#[test]
fn borders_are_written() {
    let side = BorderSide::thin(Color::BLACK);
    let xlsx = export(
        FastExcel::new()
            .rows_style(Style::new().border(Border::all(side)))
            .data(users()),
        Format::Xlsx,
    );
    let styles = zip_entry(&xlsx, "xl/styles.xml");

    assert!(styles.contains("<left style=\"thin\">"), "{styles}");
    assert!(styles.contains("<bottom style=\"thin\">"), "{styles}");
}

#[test]
fn styles_do_not_change_the_data() {
    let xlsx = export(
        FastExcel::new()
            .header_style(Style::new().font_bold())
            .rows_style(Style::new().font_italic())
            .data(users()),
        Format::Xlsx,
    );
    let back = import(xlsx, Format::Xlsx);

    assert_eq!(texts(&back), [["1", "Jane", "660123456"], ["2", "John", "770000001"]]);
}

#[test]
fn auto_size_columns_sets_widths_from_the_content() {
    let rows = vec![
        row! { "short" => "a", "long" => "a much longer piece of text here" },
        row! { "short" => "b", "long" => "c" },
    ];
    let xlsx = export(FastExcel::new().auto_size_columns().data(rows), Format::Xlsx);
    let sheet = zip_entry(&xlsx, "xl/worksheets/sheet1.xml");

    // `short` is as wide as its header (5) plus 2, `long` as its longest value (32) plus 2.
    assert!(
        sheet.contains("<col min=\"1\" max=\"1\" width=\"7.7109375\""),
        "{sheet}"
    );
    assert!(
        sheet.contains("<col min=\"2\" max=\"2\" width=\"34.7109375\""),
        "{sheet}"
    );
}

#[test]
fn auto_size_columns_respects_the_bounds() {
    let rows = vec![row! { "a" => "x", "b" => "y".repeat(100) }];
    let xlsx = export(
        FastExcel::new().auto_size_columns_with(true, 30.0, 12.0).data(rows),
        Format::Xlsx,
    );
    let sheet = zip_entry(&xlsx, "xl/worksheets/sheet1.xml");

    assert!(
        sheet.contains("min=\"1\" max=\"1\" width=\"12.7109375\""),
        "narrow column raised to 12: {sheet}"
    );
    assert!(
        sheet.contains("min=\"2\" max=\"2\" width=\"30.7109375\""),
        "wide column cut to 30: {sheet}"
    );
}

#[test]
fn explicit_column_widths_win_over_auto_size() {
    let xlsx = export(
        FastExcel::new()
            .auto_size_columns()
            .set_column_width(40.0, 1)
            .set_column_width_for_range(15.0, 2, 3)
            .data(users()),
        Format::Xlsx,
    );
    let sheet = zip_entry(&xlsx, "xl/worksheets/sheet1.xml");

    assert!(sheet.contains("min=\"1\" max=\"1\" width=\"40.7109375\""), "{sheet}");
    assert!(sheet.contains("width=\"15.7109375\""), "{sheet}");
}

#[test]
fn ods_gets_explicit_column_widths() {
    let ods = export(FastExcel::new().set_column_width(20.0, "B").data(users()), Format::Ods);
    let content = zip_entry(&ods, "content.xml");

    assert!(content.contains("style:column-width=\"3.800cm\""), "{content}");
    assert!(content.contains("table:number-columns-repeated"), "{content}");
    assert_eq!(import(ods, Format::Ods).len(), 2);
}

#[test]
fn right_to_left_sheets() {
    let xlsx = export(FastExcel::new().right_to_left().data(users()), Format::Xlsx);

    assert!(zip_entry(&xlsx, "xl/worksheets/sheet1.xml").contains("rightToLeft=\"1\""));
}

#[test]
fn transposed_exports_write_every_column_as_a_row() {
    let csv = export(
        FastExcel::new()
            .transpose()
            .data(users())
            .configure_csv(',', '"', "UTF-8", false),
        Format::Csv,
    );

    assert_eq!(
        String::from_utf8(csv).unwrap(),
        "id,1,2\nname,Jane,John\nphone,660123456,770000001\n"
    );
}

#[test]
fn sheet_collections_write_named_sheets() {
    let sheets = SheetCollection::new()
        .sheet("Users", users())
        .sheet("Projects", vec![row! { "title" => "Rust" }])
        .unnamed(vec![row! { "x" => 1 }]);
    let xlsx = export(FastExcel::new().data(sheets), Format::Xlsx);
    let workbook = zip_entry(&xlsx, "xl/workbook.xml");

    assert!(
        workbook.contains("name=\"Users\"")
            && workbook.contains("name=\"Projects\"")
            && workbook.contains("name=\"Sheet3\""),
        "{workbook}"
    );
}

#[test]
fn csv_cannot_hold_several_sheets() {
    let sheets = SheetCollection::new().sheet("A", users()).sheet("B", users());
    let error = FastExcel::new().data(sheets).export_to_vec(Format::Csv).unwrap_err();

    assert!(matches!(error, Error::MultipleSheets(Format::Csv)), "{error}");
}

#[test]
fn duplicate_and_invalid_sheet_names_are_errors() {
    let duplicate = SheetCollection::new().sheet("A", users()).sheet("a", users());
    assert!(matches!(
        FastExcel::new().data(duplicate).export_to_vec(Format::Xlsx),
        Err(Error::InvalidOption(_))
    ));

    let long = SheetCollection::new().sheet("x".repeat(40), users());
    assert!(matches!(
        FastExcel::new().data(long).export_to_vec(Format::Xlsx),
        Err(Error::XlsxWrite(_))
    ));

    let bad = SheetCollection::new().sheet("a/b", users());
    assert!(FastExcel::new().data(bad).export_to_vec(Format::Xlsx).is_err());
}

#[test]
fn a_callback_maps_items_and_skips_rows_by_returning_none() {
    let sheet = Sheet::map(
        vec![("Jane", true), ("Gone", false), ("John", true)],
        |(name, active)| active.then(|| row! { "Name" => name.to_uppercase() }),
    );
    let back = import(export(FastExcel::new().data(sheet), Format::Xlsx), Format::Xlsx);

    assert_eq!(texts(&back), [["JANE"], ["JOHN"]]);
}

#[test]
fn a_failing_row_source_stops_the_export_and_reports_the_error() {
    let rows: Vec<Result<Row, std::io::Error>> =
        vec![Ok(row! { "a" => 1 }), Err(std::io::Error::other("cursor broke"))];
    let error = FastExcel::new()
        .data(Sheet::try_rows(rows))
        .export_to_vec(Format::Csv)
        .unwrap_err();

    assert!(matches!(error, Error::Callback(_)));
    assert!(error.to_string().contains("cursor broke"));
}

#[test]
fn empty_data_still_makes_a_valid_file() {
    for format in [Format::Xlsx, Format::Ods] {
        let bytes = export(FastExcel::new().data(Vec::<Row>::new()), format);

        assert!(import(bytes, format).is_empty(), "{format}");
    }
    assert_eq!(
        export(FastExcel::new().data(Vec::<Row>::new()), Format::Csv),
        b"\xEF\xBB\xBF"
    );
}

#[test]
fn nulls_and_non_finite_numbers_become_empty_cells() {
    let rows = vec![row! { "a" => Value::Null, "b" => f64::NAN, "c" => Some(3), "d" => None::<i32> }];
    let back = import(export(FastExcel::new().data(rows), Format::Xlsx), Format::Xlsx);

    assert_eq!(back[0].get("a"), Some(&Value::Null));
    assert_eq!(back[0].get("b"), Some(&Value::Null));
    assert_eq!(back[0].get("c"), Some(&Value::Int(3)));
    assert_eq!(back[0].get("d"), Some(&Value::Null));
}

#[test]
fn the_push_writer_writes_sheets_row_by_row() {
    let mut buffer = std::io::Cursor::new(Vec::new());
    let mut writer = FastExcel::new().exporter(Format::Xlsx, &mut buffer).unwrap();
    writer.start_sheet("First").unwrap();
    writer.write_row(row! { "id" => 1 }).unwrap();
    writer.write_row(row! { "id" => 2 }).unwrap();
    writer.start_sheet("Second").unwrap();
    writer.write_row(row! { "name" => "x" }).unwrap();
    writer.finish().unwrap();
    let bytes = buffer.into_inner();

    let sheets = FastExcel::new()
        .import_sheets(laravel_fastexcel::Input::bytes(bytes))
        .unwrap();
    assert_eq!(sheets.names().collect::<Vec<_>>(), ["First", "Second"]);
    assert_eq!(sheets.get("First").unwrap().len(), 2);
    assert_eq!(sheets.get("Second").unwrap()[0].string("name"), "x");
}

#[test]
fn the_push_writer_without_a_sheet_starts_sheet1() {
    let mut buffer = std::io::Cursor::new(Vec::new());
    let mut writer = FastExcel::new().exporter(Format::Ods, &mut buffer).unwrap();
    writer.write_row(row! { "a" => 1 }).unwrap();
    writer.finish().unwrap();
    let sheets = FastExcel::new()
        .import_sheets(laravel_fastexcel::Input::bytes(buffer.into_inner()))
        .unwrap();

    assert_eq!(sheets.names().collect::<Vec<_>>(), ["Sheet1"]);
}

#[test]
fn a_second_csv_sheet_is_rejected_by_the_push_writer() {
    let mut writer = FastExcel::new().csv_exporter(Vec::new()).unwrap();
    writer.start_sheet("a").unwrap();

    assert!(matches!(writer.start_sheet("b"), Err(Error::MultipleSheets(_))));
}

#[test]
fn export_writes_a_file_and_returns_its_absolute_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("users.csv");
    let written = FastExcel::new().data(users()).export(&path).unwrap();

    assert!(written.is_absolute());
    assert_eq!(written.file_name().unwrap(), "users.csv");
    let text = std::fs::read_to_string(&written).unwrap();
    assert!(
        text.starts_with('\u{feff}'),
        "csv files start with a byte order mark by default"
    );
    assert_eq!(FastExcel::new().import(&written).unwrap().len(), 2);
}

#[test]
fn the_format_is_picked_from_the_name_and_defaults_to_xlsx() {
    let dir = tempfile::tempdir().unwrap();

    for (name, magic) in [
        ("a.xlsx", &b"PK"[..]),
        ("b.ods", b"PK"),
        ("c.data", b"PK"),
        ("d.CSV", b"\xEF\xBB\xBF"),
    ] {
        let path = dir.path().join(name);
        FastExcel::new().data(users()).export(&path).unwrap();

        assert!(std::fs::read(&path).unwrap().starts_with(magic), "{name}");
    }
    assert!(common::zip_names(&std::fs::read(dir.path().join("b.ods")).unwrap()).contains(&"content.xml".to_owned()));
    assert!(
        common::zip_names(&std::fs::read(dir.path().join("c.data")).unwrap()).contains(&"xl/workbook.xml".to_owned())
    );
}

#[test]
fn a_failed_export_removes_the_partial_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.csv");
    let rows: Vec<Result<Row, std::io::Error>> = vec![Ok(row! { "a" => 1 }), Err(std::io::Error::other("boom"))];

    assert!(FastExcel::new().data(Sheet::try_rows(rows)).export(&path).is_err());
    assert!(!path.exists());
}

#[test]
fn invalid_options_are_reported_by_the_next_operation() {
    let bad_column = FastExcel::new().limit_columns("1A").data(users());
    assert!(matches!(
        bad_column.export_to_vec(Format::Csv),
        Err(Error::InvalidColumn(_))
    ));

    let bad_charset = FastExcel::new()
        .configure_csv(',', '"', "no-such-charset", true)
        .data(users());
    assert!(matches!(
        bad_charset.export_to_vec(Format::Csv),
        Err(Error::Encoding(_))
    ));

    let same = FastExcel::new().configure_csv(';', ';', "UTF-8", true).data(users());
    assert!(matches!(same.export_to_vec(Format::Csv), Err(Error::InvalidOption(_))));

    let width = FastExcel::new().set_column_width(300.0, 1).data(users());
    assert!(width.export_to_vec(Format::Xlsx).is_err());
}

#[cfg(feature = "serde")]
#[test]
fn rows_serialize_from_structs() {
    #[derive(serde::Serialize)]
    struct User {
        id: u32,
        name: &'static str,
        admin: bool,
        tags: Vec<&'static str>,
    }
    let sheet = Sheet::from_serialize(vec![User {
        id: 1,
        name: "Jane",
        admin: true,
        tags: vec!["a", "b"],
    }]);
    let back = import(export(FastExcel::new().data(sheet), Format::Xlsx), Format::Xlsx);

    assert_eq!(back[0].keys(), ["id", "name", "admin", "tags"], "field order is kept");
    assert_eq!(back[0].get("admin"), Some(&Value::Bool(true)));
    assert_eq!(back[0].string("tags"), "[\"a\",\"b\"]");
}
