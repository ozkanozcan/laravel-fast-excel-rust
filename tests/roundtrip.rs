//! Export then import for every format: values survive the trip.

use laravel_fastexcel::{DateTime, FastExcel, Format, Input, Row, Value, row};

fn sample() -> Vec<Row> {
    vec![
        row! { "id" => 1, "name" => "Jane", "score" => 9.5, "active" => true, "born" => DateTime::ymd(1990, 5, 17) },
        row! { "id" => 2, "name" => "John Ünal", "score" => 7.25, "active" => false, "born" => DateTime::ymd_hms(1985, 12, 1, 8, 30, 15) },
    ]
}

fn round_trip(format: Format) -> Vec<Row> {
    let bytes = FastExcel::new().data(sample()).export_to_vec(format).expect("export");

    FastExcel::new()
        .import(Input::bytes(bytes).format(format))
        .expect("import")
}

#[test]
fn xlsx_round_trip_keeps_types() {
    let rows = round_trip(Format::Xlsx);

    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].keys(), ["id", "name", "score", "active", "born"]);
    assert_eq!(rows[0].get("id"), Some(&Value::Int(1)));
    assert_eq!(rows[0].get("name"), Some(&Value::String("Jane".into())));
    assert_eq!(rows[0].get("score"), Some(&Value::Float(9.5)));
    assert_eq!(rows[0].get("active"), Some(&Value::Bool(true)));
    assert_eq!(rows[0].get("born"), Some(&Value::DateTime(DateTime::ymd(1990, 5, 17))));
    assert_eq!(rows[1].get("name"), Some(&Value::String("John Ünal".into())));
    assert_eq!(
        rows[1].get("born"),
        Some(&Value::DateTime(DateTime::ymd_hms(1985, 12, 1, 8, 30, 15)))
    );
}

#[test]
fn ods_round_trip_keeps_types() {
    let rows = round_trip(Format::Ods);

    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].keys(), ["id", "name", "score", "active", "born"]);
    assert_eq!(rows[0].get("id"), Some(&Value::Int(1)));
    assert_eq!(rows[0].get("name"), Some(&Value::String("Jane".into())));
    assert_eq!(rows[0].get("score"), Some(&Value::Float(9.5)));
    assert_eq!(rows[0].get("active"), Some(&Value::Bool(true)));
    assert_eq!(rows[0].get("born"), Some(&Value::DateTime(DateTime::ymd(1990, 5, 17))));
    assert_eq!(
        rows[1].get("born"),
        Some(&Value::DateTime(DateTime::ymd_hms(1985, 12, 1, 8, 30, 15)))
    );
}

#[test]
fn csv_round_trip_is_text() {
    let rows = round_trip(Format::Csv);

    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].string("id"), "1");
    assert_eq!(rows[0].string("score"), "9.5");
    assert_eq!(rows[0].string("born"), "1990-05-17");
    assert_eq!(rows[1].string("born"), "1985-12-01 08:30:15");
    assert_eq!(rows[1].string("name"), "John Ünal");
}

mod special {
    use super::*;

    const AWKWARD: [&str; 9] = [
        "<tag attr=\"x\">&amp; 'quotes'</tag>",
        "tab\there",
        "line one\nline two\nline three",
        "  leading and trailing  ",
        "many    spaces   inside",
        "emoji 😀 and 日本語 and Ünïcödé",
        "=not a formula when escaped",
        "semi;colon, comma \"quote\"",
        "ends with backslash \\",
    ];

    #[test]
    fn awkward_text_survives_every_format() {
        for format in [Format::Xlsx, Format::Ods, Format::Csv] {
            let rows: Vec<Row> = AWKWARD
                .iter()
                .map(|text| row! { "text" => *text, "after" => "x" })
                .collect();
            let bytes = FastExcel::new()
                .escape_formulas()
                .data(rows)
                .export_to_vec(format)
                .unwrap();
            let back = FastExcel::new().import(Input::bytes(bytes).format(format)).unwrap();

            assert_eq!(back.len(), AWKWARD.len(), "{format}");
            for (row, expected) in back.iter().zip(AWKWARD) {
                assert_eq!(row.string("text"), expected, "{format}");
                assert_eq!(row.string("after"), "x", "{format}");
            }
        }
    }

    #[test]
    fn wide_rows_and_long_text() {
        let long = "x".repeat(30_000);
        let mut wide = Row::new();
        for column in 0..300 {
            wide.push(format!("c{column}"), column);
        }
        wide.push("long", long.as_str());
        for format in [Format::Xlsx, Format::Ods, Format::Csv] {
            let bytes = FastExcel::new().data(vec![wide.clone()]).export_to_vec(format).unwrap();
            let back = FastExcel::new().import(Input::bytes(bytes).format(format)).unwrap();

            assert_eq!(back[0].len(), 301, "{format}");
            assert_eq!(back[0].int("c299"), Some(299), "{format}");
            assert_eq!(back[0].string("long"), long, "{format}");
        }
    }

    #[test]
    fn gaps_between_cells_are_kept() {
        let rows = vec![row! { "a" => 1, "b" => Value::Null, "c" => Value::Null, "d" => 4 }];
        for format in [Format::Xlsx, Format::Ods, Format::Csv] {
            let bytes = FastExcel::new().data(rows.clone()).export_to_vec(format).unwrap();
            let back = FastExcel::new().import(Input::bytes(bytes).format(format)).unwrap();

            assert_eq!(back[0].keys(), ["a", "b", "c", "d"], "{format}");
            assert!(back[0].get("b").unwrap().is_null(), "{format}");
            assert_eq!(back[0].int("d"), Some(4), "{format}");
        }
    }

    #[test]
    fn a_large_export_streams_from_an_iterator() {
        let rows =
            (0..50_000).map(|n| row! { "id" => n, "name" => format!("user {n}"), "score" => f64::from(n) / 4.0 });
        for format in [Format::Xlsx, Format::Csv] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join(format!("big.{format}"));
            FastExcel::new()
                .data(laravel_fastexcel::Sheet::new(rows.clone()))
                .export(&path)
                .unwrap();

            let mut count = 0_i64;
            let mut last = None;
            for row in FastExcel::new().import_lazy(path) {
                let row = row.unwrap();
                assert_eq!(row.int("id"), Some(count), "{format}");
                count += 1;
                last = Some(row);
            }

            assert_eq!(count, 50_000, "{format}");
            assert_eq!(last.unwrap().string("name"), "user 49999", "{format}");
        }
    }

    #[test]
    fn dates_outside_the_excel_range_are_kept_as_text() {
        let rows = vec![row! { "old" => DateTime::ymd(1800, 1, 1), "new" => DateTime::ymd(2100, 2, 3) }];
        let bytes = FastExcel::new().data(rows).export_to_vec(Format::Xlsx).unwrap();
        let back = FastExcel::new()
            .import(Input::bytes(bytes).format(Format::Xlsx))
            .unwrap();

        assert_eq!(back[0].string("old"), "1800-01-01");
        assert_eq!(back[0].get("new"), Some(&Value::DateTime(DateTime::ymd(2100, 2, 3))));
    }

    #[test]
    fn times_of_day_and_milliseconds() {
        let rows = vec![
            row! { "stamp" => DateTime { year: 2024, month: 2, day: 29, hour: 23, minute: 59, second: 58, millisecond: 250 } },
        ];
        let bytes = FastExcel::new().data(rows).export_to_vec(Format::Xlsx).unwrap();
        let back = FastExcel::new()
            .import(Input::bytes(bytes).format(Format::Xlsx))
            .unwrap();
        let stamp = back[0].get("stamp").and_then(Value::as_datetime).unwrap();

        assert_eq!(
            (
                stamp.year,
                stamp.month,
                stamp.day,
                stamp.hour,
                stamp.minute,
                stamp.second
            ),
            (2024, 2, 29, 23, 59, 58)
        );
        assert!(stamp.millisecond.abs_diff(250) <= 1, "{stamp:?}");
    }

    #[test]
    fn rows_can_be_any_into_row_type() {
        use std::collections::BTreeMap;

        let mut map = BTreeMap::new();
        map.insert("b", 2);
        map.insert("a", 1);
        let sheets = laravel_fastexcel::SheetCollection::new()
            .sheet("pairs", vec![vec![("x", 1), ("y", 2)]])
            .sheet("map", vec![map])
            .sheet("lists", vec![vec![Value::from("p"), Value::from(7)]])
            .sheet("array", vec![[Value::from(true), Value::Null]]);
        let bytes = FastExcel::new().data(sheets).export_to_vec(Format::Xlsx).unwrap();
        let imported = FastExcel::new()
            .without_headers()
            .import_sheets(Input::bytes(bytes))
            .unwrap();

        assert_eq!(imported.get("pairs").unwrap().len(), 2, "keyed rows write their header");
        assert_eq!(
            imported.get("map").unwrap()[0]
                .values()
                .map(|v| v.to_text().into_owned())
                .collect::<Vec<_>>(),
            ["a", "b"]
        );
        assert_eq!(
            imported.get("lists").unwrap().len(),
            1,
            "positional rows write no header"
        );
        assert_eq!(imported.get("array").unwrap().len(), 1);
    }
}
