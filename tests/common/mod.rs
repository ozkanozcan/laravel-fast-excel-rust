//! Helpers shared by the integration tests.
#![allow(dead_code)]

use std::io::{Cursor, Read};

use laravel_fastexcel::{FastExcel, Format, Input, Row};

/// The text of one entry of a zip based file (xlsx, ods).
pub fn zip_entry(bytes: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).expect("a zip archive");
    let mut file = archive.by_name(name).unwrap_or_else(|_| panic!("entry {name} exists"));
    let mut text = String::new();
    file.read_to_string(&mut text).expect("utf-8 xml");

    text
}

pub fn zip_names(bytes: &[u8]) -> Vec<String> {
    let archive = zip::ZipArchive::new(Cursor::new(bytes)).expect("a zip archive");

    archive
        .file_names()
        .filter_map(Result::ok)
        .map(|name| name.into_owned())
        .collect()
}

pub fn export(excel: FastExcel, format: Format) -> Vec<u8> {
    excel.export_to_vec(format).expect("export succeeds")
}

pub fn import(bytes: Vec<u8>, format: Format) -> Vec<Row> {
    FastExcel::new()
        .import(Input::bytes(bytes).format(format))
        .expect("import succeeds")
}

/// The values of every row as text, header excluded.
pub fn texts(rows: &[Row]) -> Vec<Vec<String>> {
    rows.iter()
        .map(|row| row.values().map(|value| value.to_text().into_owned()).collect())
        .collect()
}
