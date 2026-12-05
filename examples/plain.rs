//! The core without a framework: export to the three formats, read the files back and stream a big export.
//!
//! ```shell
//! cargo run --example plain --no-default-features
//! ```

use laravel_fastexcel::{Cell, Color, FastExcel, Format, Sheet, SheetCollection, Style, row};

fn main() -> laravel_fastexcel::Result<()> {
    let dir = std::env::temp_dir().join("laravel-fastexcel-example");
    std::fs::create_dir_all(&dir)?;

    let users = || {
        vec![
            row! { "id" => 1, "name" => "Jane", "phone" => "0660123456" },
            row! { "id" => 2, "name" => "John", "phone" => "0770000001" },
        ]
    };

    // The format comes from the name, like in the PHP package: csv, ods or (anything else) xlsx.
    for name in ["users.xlsx", "users.csv", "users.ods"] {
        let path = FastExcel::new().data(users()).export(dir.join(name))?;
        println!("wrote {}", path.display());
    }

    // Styles and column options.
    FastExcel::new()
        .header_style(Style::new().font_bold().background_color(Color::YELLOW))
        .rows_style(Style::new().font_size(12.0))
        .auto_size_columns()
        .data(users())
        .export(dir.join("styled.xlsx"))?;

    // Several sheets, one of them built with a callback that skips rows.
    let sheets = SheetCollection::new().sheet("Users", users()).push(
        Sheet::map(vec![("a@x.com", true), ("b@x.com", false)], |(email, active)| {
            active.then(|| row! { "Email" => Cell::styled(email, Style::new().font_italic()) })
        })
        .named("Active"),
    );
    FastExcel::new().data(sheets).export(dir.join("sheets.xlsx"))?;

    // Import: the header row names the columns of every row.
    for row in FastExcel::new().import(dir.join("users.xlsx"))? {
        println!("{} {}", row.string("id"), row.string("name"));
    }

    // Import every sheet, or one by name.
    let imported = FastExcel::new().import_sheets(dir.join("sheets.xlsx"))?;
    println!("sheets: {:?}", imported.names().collect::<Vec<_>>());
    let active = FastExcel::new().sheet("Active").import(dir.join("sheets.xlsx"))?;
    println!("active rows: {}", active.len());

    // A large export streams: rows are pulled from the iterator one at a time.
    let big = (0..100_000).map(|n| row! { "id" => n, "name" => format!("user {n}") });
    FastExcel::new().data(Sheet::new(big)).export(dir.join("big.xlsx"))?;

    // ...and a large import can stream too, on a background thread.
    let mut count = 0;
    for row in FastExcel::new().import_lazy(dir.join("big.xlsx")) {
        row?;
        count += 1;
    }
    println!("streamed {count} rows");

    // Rows that arrive from anywhere (an async cursor, a channel) go through the push writer.
    let mut buffer = std::io::Cursor::new(Vec::new());
    let mut writer = FastExcel::new().exporter(Format::Csv, &mut buffer)?;
    writer.write_row(row! { "id" => 1 })?;
    writer.finish()?;
    println!("{} bytes of csv", buffer.into_inner().len());

    Ok(())
}
