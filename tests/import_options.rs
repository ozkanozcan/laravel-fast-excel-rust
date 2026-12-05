//! Import options: sheets, header handling, row and column windows, callbacks, lazy reading.

mod common;

use common::{export, texts};
use laravel_fastexcel::{Error, FastExcel, Format, Input, Row, SheetCollection, Value, row};

const BOTH: [Format; 2] = [Format::Xlsx, Format::Ods];
const ALL: [Format; 3] = [Format::Xlsx, Format::Ods, Format::Csv];

fn numbered(count: usize) -> Vec<Row> {
    (1..=count)
        .map(|n| row! { "n" => n as i64, "name" => format!("row {n}") })
        .collect()
}

fn file(rows: Vec<Row>, format: Format) -> Input<'static> {
    Input::bytes(export(FastExcel::new().data(rows), format)).format(format)
}

#[test]
fn the_first_row_is_the_header_by_default() {
    for format in ALL {
        let rows = FastExcel::new().import(file(numbered(3), format)).unwrap();

        assert_eq!(rows.len(), 3, "{format}");
        assert_eq!(rows[0].keys(), ["n", "name"], "{format}");
        assert_eq!(rows[2].string("name"), "row 3", "{format}");
    }
}

#[test]
fn without_headers_every_row_is_data() {
    for format in ALL {
        let rows = FastExcel::new()
            .without_headers()
            .import(file(numbered(2), format))
            .unwrap();

        assert_eq!(
            texts(&rows),
            [["n", "name"], ["1", "row 1"], ["2", "row 2"]],
            "{format}"
        );
        assert!(rows[0].is_positional());
    }
}

#[test]
fn start_row_is_also_the_header_row() {
    for format in ALL {
        // Rows 2 and 3 are data; starting at row 2 makes `1 / row 1` the header.
        let rows = FastExcel::new().start_row(2).import(file(numbered(3), format)).unwrap();

        assert_eq!(rows[0].keys(), ["1", "row 1"], "{format}");
        assert_eq!(texts(&rows), [["2", "row 2"], ["3", "row 3"]], "{format}");
    }
}

#[test]
fn header_row_with_start_row_reads_chunks_with_the_right_names() {
    for format in ALL {
        let bytes = export(FastExcel::new().data(numbered(10)), format);
        // Data begins on row 2; chunks of 4.
        let chunk = |page: usize| {
            FastExcel::new()
                .header_row(1)
                .start_row(2 + page * 4)
                .limit_rows(4)
                .import(Input::bytes(bytes.clone()).format(format))
                .unwrap()
        };

        let first = chunk(0);
        assert_eq!(first[0].keys(), ["n", "name"], "{format}");
        assert_eq!(
            first.iter().map(|r| r.int("n").unwrap()).collect::<Vec<_>>(),
            [1, 2, 3, 4],
            "{format}"
        );
        assert_eq!(
            chunk(1).iter().map(|r| r.int("n").unwrap()).collect::<Vec<_>>(),
            [5, 6, 7, 8],
            "{format}"
        );
        assert_eq!(
            chunk(2).iter().map(|r| r.int("n").unwrap()).collect::<Vec<_>>(),
            [9, 10],
            "{format}"
        );
        assert!(chunk(3).is_empty());
    }
}

#[test]
fn limit_rows_counts_data_rows_only() {
    for format in ALL {
        let rows = FastExcel::new()
            .limit_rows(2)
            .import(file(numbered(5), format))
            .unwrap();

        assert_eq!(rows.len(), 2, "{format}");
    }
}

#[test]
fn limit_columns_accepts_letters_and_counts() {
    let rows = vec![row! { "a" => 1, "b" => 2, "c" => 3, "d" => 4 }];
    for format in BOTH {
        let bytes = export(FastExcel::new().data(rows.clone()), format);

        for limit in [laravel_fastexcel::ColumnRef::from("B"), 2.into(), "b".into()] {
            let back = FastExcel::new()
                .limit_columns(limit)
                .import(Input::bytes(bytes.clone()).format(format))
                .unwrap();

            assert_eq!(back[0].keys(), ["a", "b"], "{format}");
        }
    }
}

#[test]
fn only_columns_keeps_those_columns_in_the_given_order() {
    let rows = vec![row! { "a" => 1, "b" => 2, "c" => 3, "d" => 4 }];
    for format in ALL {
        let bytes = export(FastExcel::new().data(rows.clone()), format);
        let letters = FastExcel::new()
            .only_columns(["D", "A"])
            .import(Input::bytes(bytes.clone()).format(format))
            .unwrap();
        let numbers = FastExcel::new()
            .only_columns([4, 1])
            .import(Input::bytes(bytes).format(format))
            .unwrap();

        assert_eq!(letters[0].keys(), ["d", "a"], "{format}");
        assert_eq!(letters, numbers);
        assert_eq!(texts(&letters), [["4", "1"]]);
    }
}

#[test]
fn only_columns_and_limit_columns_replace_each_other() {
    let bytes = export(
        FastExcel::new().data(vec![row! { "a" => 1, "b" => 2, "c" => 3 }]),
        Format::Xlsx,
    );
    let input = || Input::bytes(bytes.clone()).format(Format::Xlsx);

    let only_wins = FastExcel::new()
        .limit_columns(1)
        .only_columns(["B", "C"])
        .import(input())
        .unwrap();
    assert_eq!(only_wins[0].keys(), ["b", "c"]);

    let limit_wins = FastExcel::new()
        .only_columns(["B", "C"])
        .limit_columns(1)
        .import(input())
        .unwrap();
    assert_eq!(limit_wins[0].keys(), ["a"]);

    let cleared = FastExcel::new()
        .only_columns(["B"])
        .only_columns(Vec::<&str>::new())
        .import(input())
        .unwrap();
    assert_eq!(cleared[0].keys(), ["a", "b", "c"]);
}

#[test]
fn invalid_column_references_are_errors() {
    let input = || file(numbered(1), Format::Xlsx);

    for bad in ["1A", "", "A1", "XFE", "ABCD"] {
        assert!(
            matches!(
                FastExcel::new().limit_columns(bad).import(input()),
                Err(Error::InvalidColumn(_))
            ),
            "{bad}"
        );
    }
    assert!(matches!(
        FastExcel::new().limit_columns(0).import(input()),
        Err(Error::InvalidColumn(_))
    ));
    assert!(matches!(
        FastExcel::new().only_columns(["A", "a"]).import(input()),
        Err(Error::InvalidColumn(_))
    ));
    assert!(matches!(
        FastExcel::new().start_row(0).import(input()),
        Err(Error::InvalidOption(_))
    ));
    assert!(matches!(
        FastExcel::new().sheet(0).import(input()),
        Err(Error::InvalidOption(_))
    ));
}

#[test]
fn sheets_are_selected_by_position_or_name() {
    let sheets = || {
        SheetCollection::new()
            .sheet("Users", vec![row! { "name" => "Jane" }])
            .sheet("Projects", vec![row! { "title" => "Rust" }])
    };
    for format in BOTH {
        let bytes = export(FastExcel::new().data(sheets()), format);
        let read = |excel: FastExcel| excel.import(Input::bytes(bytes.clone()).format(format)).unwrap();

        assert_eq!(read(FastExcel::new())[0].string("name"), "Jane", "{format}");
        assert_eq!(read(FastExcel::new().sheet(2))[0].string("title"), "Rust", "{format}");
        assert_eq!(
            read(FastExcel::new().sheet("Projects"))[0].string("title"),
            "Rust",
            "{format}"
        );
        assert_eq!(
            read(FastExcel::new().sheet("Users".to_owned()))[0].string("name"),
            "Jane",
            "{format}"
        );
    }
}

#[test]
fn a_missing_sheet_is_an_error() {
    let input = || file(numbered(1), Format::Xlsx);

    assert!(matches!(
        FastExcel::new().sheet(3).import(input()),
        Err(Error::SheetNotFound(_))
    ));
    assert!(matches!(
        FastExcel::new().sheet("Nope").import(input()),
        Err(Error::SheetNotFound(_))
    ));
    assert!(matches!(
        FastExcel::new().sheet(2).import(file(numbered(1), Format::Csv)),
        Err(Error::SheetNotFound(_))
    ));
}

#[test]
fn import_sheets_returns_every_sheet_with_its_name() {
    let sheets = SheetCollection::new()
        .sheet("Users", vec![row! { "name" => "Jane" }, row! { "name" => "John" }])
        .sheet("Projects", vec![row! { "title" => "Rust" }]);
    for format in BOTH {
        let bytes = export(FastExcel::new().data(sheets_clone()), format);
        let imported = FastExcel::new()
            .import_sheets(Input::bytes(bytes).format(format))
            .unwrap();

        assert_eq!(imported.names().collect::<Vec<_>>(), ["Users", "Projects"], "{format}");
        assert_eq!(imported.get("Users").unwrap().len(), 2);
        assert_eq!(imported[1].rows[0].string("title"), "Rust");
        assert!(imported.get("missing").is_none());
    }
    drop(sheets);

    fn sheets_clone() -> SheetCollection {
        SheetCollection::new()
            .sheet("Users", vec![row! { "name" => "Jane" }, row! { "name" => "John" }])
            .sheet("Projects", vec![row! { "title" => "Rust" }])
    }
}

#[test]
fn import_sheets_of_a_csv_has_one_sheet() {
    let imported = FastExcel::new().import_sheets(file(numbered(2), Format::Csv)).unwrap();

    assert_eq!(imported.names().collect::<Vec<_>>(), ["Sheet1"]);
    assert_eq!(imported.len(), 1);
}

#[test]
fn import_sheets_with_gives_the_callback_the_sheet_name() {
    let sheets = SheetCollection::new()
        .sheet(
            "Users",
            vec![
                row! { "email" => "a@x.com", "n" => 1 },
                row! { "email" => "", "n" => 2 },
            ],
        )
        .sheet(
            "Other",
            vec![
                row! { "email" => "", "n" => 3 },
                row! { "email" => "b@x.com", "n" => 4 },
            ],
        );
    let bytes = export(FastExcel::new().data(sheets), Format::Xlsx);

    let kept = FastExcel::new()
        .import_sheets_with(Input::bytes(bytes).format(Format::Xlsx), |sheet, row| {
            // Skip rows without an email on the Users sheet only.
            if sheet == "Users" && row.string("email").is_empty() {
                return Ok::<_, std::convert::Infallible>(None);
            }

            Ok(Some(format!("{sheet}:{}", row.string("email"))))
        })
        .unwrap();

    assert_eq!(kept, ["Users:a@x.com", "Other:", "Other:b@x.com"]);
}

#[test]
fn empty_and_repeated_headers_get_usable_names() {
    let rows = vec![
        row!["Name", "", "Name", "Name", "", "Last"],
        row!["Jane", "x", "y", "z", "w", "v"],
    ];
    for format in BOTH {
        let bytes = export(FastExcel::new().without_headers().data(rows.clone()), format);
        let back = FastExcel::new().import(Input::bytes(bytes).format(format)).unwrap();

        assert_eq!(
            back[0].keys(),
            ["Name", "column_2", "Name_2", "Name_3", "column_5", "Last"],
            "{format}"
        );
    }
}

#[test]
fn short_rows_are_padded_and_long_rows_are_cut_to_the_header() {
    let rows = vec![row!["a", "b", "c"], row![1], row![1, 2, 3, 4, 5]];
    let bytes = export(FastExcel::new().data(rows), Format::Xlsx);
    let back = FastExcel::new()
        .import(Input::bytes(bytes).format(Format::Xlsx))
        .unwrap();

    assert_eq!(
        back[0].values().cloned().collect::<Vec<_>>(),
        [Value::Int(1), Value::Null, Value::Null]
    );
    assert_eq!(back[1].len(), 3);
    assert_eq!(back[1].int("c"), Some(3));
}

#[test]
fn empty_rows_are_skipped_but_still_count_for_row_numbers() {
    // Rows: 1 header, 2 data, 3 empty, 4 data.
    let rows = vec![row!["n"], row![1], Row::list([Value::Null]), row![3]];
    for format in BOTH {
        let bytes = export(FastExcel::new().data(rows.clone()), format);
        let all = FastExcel::new()
            .import(Input::bytes(bytes.clone()).format(format))
            .unwrap();
        assert_eq!(texts(&all), [["1"], ["3"]], "{format}");

        // Starting at row 4 reads only the last row; the empty row 3 counted.
        let from_four = FastExcel::new()
            .header_row(1)
            .start_row(4)
            .import(Input::bytes(bytes).format(format))
            .unwrap();
        assert_eq!(texts(&from_four), [["3"]], "{format}");
    }
}

#[test]
fn import_map_collects_what_the_callback_returns_and_skips_none() {
    for format in ALL {
        let names = FastExcel::new()
            .import_map(file(numbered(4), format), |row| {
                (row.int("n").unwrap() % 2 == 0).then(|| row.string("name"))
            })
            .unwrap();

        assert_eq!(names, ["row 2", "row 4"], "{format}");
    }
}

#[test]
fn import_with_stops_at_the_first_callback_error() {
    let mut seen = 0;
    let result = FastExcel::new().import_with(file(numbered(5), Format::Xlsx), |row| {
        seen += 1;
        if row.int("n") == Some(3) {
            Err(std::io::Error::other("insert failed"))
        } else {
            Ok(Some(row))
        }
    });

    assert!(matches!(result, Err(Error::Callback(_))));
    assert_eq!(seen, 3);
}

#[test]
fn a_callback_returning_none_keeps_no_rows() {
    let mut count = 0;
    let kept: Vec<()> = FastExcel::new()
        .import_map(file(numbered(100), Format::Csv), |_| {
            count += 1;
            None
        })
        .unwrap();

    assert!(kept.is_empty());
    assert_eq!(count, 100);
}

#[test]
fn lazy_import_yields_rows_one_by_one() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["lazy.xlsx", "lazy.csv", "lazy.ods"] {
        let path = dir.path().join(name);
        FastExcel::new().data(numbered(1_000)).export(&path).unwrap();

        let mut total = 0;
        let mut sum = 0;
        for row in FastExcel::new().import_lazy(path.clone()) {
            let row = row.unwrap();
            total += 1;
            sum += row.int("n").unwrap();
        }

        assert_eq!(total, 1_000, "{name}");
        assert_eq!(sum, 500_500, "{name}");
    }
}

#[test]
fn lazy_import_honours_limit_rows_and_stops_when_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.csv");
    FastExcel::new().data(numbered(5_000)).export(&path).unwrap();

    assert_eq!(FastExcel::new().limit_rows(10).import_lazy(path.clone()).count(), 10);

    let mut lazy = FastExcel::new().import_lazy(path);
    assert!(lazy.next().is_some());
    drop(lazy);
}

#[test]
fn lazy_import_reports_errors_as_the_last_item() {
    let missing = FastExcel::new()
        .import_lazy("/definitely/not/here.xlsx")
        .collect::<Vec<_>>();
    assert_eq!(missing.len(), 1);
    assert!(matches!(missing[0], Err(Error::Io(_))));

    let transposed = FastExcel::new().transpose().import_lazy("x.csv").collect::<Vec<_>>();
    assert!(matches!(
        transposed[0],
        Err(Error::InvalidOption(_)) | Err(Error::Unsupported(_))
    ));
}

#[test]
fn transposed_import_turns_columns_into_rows() {
    for format in ALL {
        let rows = FastExcel::new().transpose().import(file(numbered(2), format)).unwrap();

        assert_eq!(texts(&rows), [["n", "1", "2"], ["name", "row 1", "row 2"]], "{format}");
    }
}

#[test]
fn the_format_is_sniffed_when_the_name_says_nothing() {
    let dir = tempfile::tempdir().unwrap();
    for (format, name) in [
        (Format::Xlsx, "upload.bin"),
        (Format::Ods, "upload.tmp"),
        (Format::Csv, "upload"),
    ] {
        let path = dir.path().join(name);
        FastExcel::new()
            .data(numbered(2))
            .export_to(format, std::fs::File::create(&path).unwrap())
            .unwrap();

        let from_path = FastExcel::new().import(&path).unwrap();
        let from_bytes = FastExcel::new()
            .import(Input::bytes(std::fs::read(&path).unwrap()))
            .unwrap();

        assert_eq!(from_path.len(), 2, "{name}");
        assert_eq!(from_path, from_bytes, "{name}");
    }
}

#[test]
fn the_format_is_picked_from_the_extension_even_with_a_different_content() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("really.csv");
    std::fs::write(&path, "a;b\n1;2\n").unwrap();
    let rows = FastExcel::new()
        .configure_csv(';', '"', "UTF-8", true)
        .import(&path)
        .unwrap();

    assert_eq!(rows[0].string("b"), "2");
}

#[test]
fn readers_can_be_files_cursors_or_streams() {
    let bytes = export(FastExcel::new().data(numbered(3)), Format::Xlsx);
    let from_cursor = FastExcel::new()
        .import(Input::reader(std::io::Cursor::new(bytes)))
        .unwrap();
    assert_eq!(from_cursor.len(), 3);

    let csv = b"a,b\n1,2\n3,4\n".to_vec();
    let from_stream = FastExcel::new()
        .import(Input::stream(std::io::Cursor::new(csv)))
        .unwrap();
    assert_eq!(texts(&from_stream), [["1", "2"], ["3", "4"]]);

    let stream_of_xlsx = FastExcel::new().import(Input::stream(std::io::Cursor::new(Vec::new())).format(Format::Xlsx));
    assert!(matches!(stream_of_xlsx, Err(Error::Unsupported(_))));
}

#[test]
fn files_that_are_not_spreadsheets_fail_cleanly() {
    let garbage = FastExcel::new().import(Input::bytes(b"PK\x03\x04 not really a zip".to_vec()).format(Format::Xlsx));
    assert!(garbage.is_err());

    let missing = FastExcel::new().import("/definitely/not/here.xlsx");
    assert!(matches!(missing, Err(Error::Io(_))));
}

#[test]
fn big_numbers_and_floats_survive_xlsx() {
    let rows =
        vec![row! { "big" => 9_007_199_254_740_992_i64, "pi" => std::f64::consts::PI, "neg" => -42, "zero" => 0.0 }];
    let back = FastExcel::new().import(file(rows, Format::Xlsx)).unwrap();

    assert_eq!(back[0].get("pi"), Some(&Value::Float(std::f64::consts::PI)));
    assert_eq!(back[0].get("neg"), Some(&Value::Int(-42)));
    assert_eq!(
        back[0].get("zero"),
        Some(&Value::Int(0)),
        "a number without a fraction is an integer"
    );
    assert!(back[0].get("big").is_some());
}
