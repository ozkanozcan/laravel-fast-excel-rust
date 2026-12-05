//! The Laravel Rust integration: provider, config section, factory, downloads and uploads.
#![cfg(feature = "laravel")]

use laravel::foundation::ApplicationBuilder;
use laravel::http::client::Attachment;
use laravel::http::{Download, IntoResponse, UploadedFile};
use laravel::testing::prelude::*;
use laravel::validation::{Valid, Validate};
use laravel_fastexcel::{
    Error, FastExcel, FastExcelConfig, FastExcelFactory, FastExcelServiceProvider, Format, Input, Row, row,
};

fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(FastExcelServiceProvider);
        })
}

fn create() -> Application {
    configure().create()
}

fn users() -> Vec<Row> {
    vec![
        row! { "id" => 1, "name" => "Şule" },
        row! { "id" => 2, "name" => "John" },
    ]
}

async fn body(response: laravel::http::Response) -> Vec<u8> {
    axum::body::to_bytes(response.into_http().into_body(), usize::MAX)
        .await
        .expect("a readable body")
        .to_vec()
}

#[laravel::test]
async fn the_config_section_has_the_documented_defaults() {
    let app = configure().create();
    let section = app.config().section::<FastExcelConfig>().clone();

    assert_eq!(section.csv_delimiter, ',');
    assert_eq!(section.csv_enclosure, '"');
    assert_eq!(section.csv_encoding, "UTF-8");
    assert!(section.csv_bom);
    assert!(!section.escape_formulas);
    assert!(!section.string_values);
    assert!(!section.auto_size_columns);
    assert_eq!(section.auto_size_max_width, 60.0);
    assert_eq!(section.auto_size_min_width, 0.0);
    assert_eq!(section.hide_prefix, None);
    assert!(!section.right_to_left);
    assert!(section.validate().is_ok());
}

#[laravel::test]
async fn the_config_section_reads_the_environment() {
    let app = configure()
        .with_envs([
            ("FASTEXCEL_CSV_DELIMITER", ";"),
            ("FASTEXCEL_CSV_ENCLOSURE", "'"),
            ("FASTEXCEL_CSV_ENCODING", "windows-1254"),
            ("FASTEXCEL_CSV_BOM", "false"),
            ("FASTEXCEL_ESCAPE_FORMULAS", "true"),
            ("FASTEXCEL_STRING_VALUES", "true"),
            ("FASTEXCEL_AUTO_SIZE_COLUMNS", "true"),
            ("FASTEXCEL_AUTO_SIZE_MAX_WIDTH", "30"),
            ("FASTEXCEL_AUTO_SIZE_MIN_WIDTH", "8"),
            ("FASTEXCEL_HIDE_PREFIX", "_"),
            ("FASTEXCEL_RIGHT_TO_LEFT", "true"),
        ])
        .create();
    let section = app.config().section::<FastExcelConfig>().clone();

    assert_eq!(section.csv_delimiter, ';');
    assert_eq!(section.csv_enclosure, '\'');
    assert_eq!(section.csv_encoding, "windows-1254");
    assert!(!section.csv_bom);
    assert!(section.escape_formulas && section.string_values && section.auto_size_columns && section.right_to_left);
    assert_eq!(section.auto_size_max_width, 30.0);
    assert_eq!(section.auto_size_min_width, 8.0);
    assert_eq!(section.hide_prefix.as_deref(), Some("_"));
    assert!(section.validate().is_ok());
}

#[laravel::test]
async fn a_bad_section_is_caught_by_validate() {
    let app = configure().with_env("FASTEXCEL_CSV_ENCODING", "klingon").create();
    let section = app.config().section::<FastExcelConfig>().clone();

    assert!(matches!(section.validate(), Err(Error::Encoding(_))));
}

#[laravel::test(app = create)]
async fn the_factory_is_resolved_and_applies_the_config(app: Application) -> laravel::Result<()> {
    let factory = app.resolve::<FastExcelFactory>().await;
    let csv = factory.make().data(users()).export_to_vec(Format::Csv)?;

    assert!(csv.starts_with(b"\xEF\xBB\xBFid,name\n"), "the default dialect");

    Ok(())
}

#[laravel::test]
async fn the_factory_uses_the_configured_dialect() -> laravel::Result<()> {
    let app = configure()
        .with_envs([
            ("FASTEXCEL_CSV_DELIMITER", ";"),
            ("FASTEXCEL_CSV_BOM", "false"),
            ("FASTEXCEL_CSV_ENCODING", "windows-1254"),
        ])
        .create();
    let factory = app.resolve::<FastExcelFactory>().await;
    let csv = factory.make().data(users()).export_to_vec(Format::Csv)?;

    assert_eq!(csv, b"id;name\n1;\xDEule\n2;John\n");

    let back = factory.make().import(Input::bytes(csv).format(Format::Csv))?;
    assert_eq!(back[0].string("name"), "Şule");

    Ok(())
}

#[laravel::test]
async fn the_factory_applies_export_options_from_the_section() -> laravel::Result<()> {
    let app = configure()
        .with_envs([("FASTEXCEL_HIDE_PREFIX", "_"), ("FASTEXCEL_STRING_VALUES", "true")])
        .create();
    let factory = app.resolve::<FastExcelFactory>().await;
    let rows = vec![row! { "id" => 7, "_secret" => "x" }];
    let bytes = factory.make().data(rows).export_to_vec(Format::Xlsx)?;
    let back = FastExcel::new().import(Input::bytes(bytes))?;

    assert_eq!(back[0].keys(), ["id"]);
    assert_eq!(
        back[0].get("id").and_then(|v| v.as_str()),
        Some("7"),
        "numbers are text with string_values"
    );

    Ok(())
}

#[laravel::test(app = create)]
async fn configured_reads_the_section_of_the_running_application(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let csv = FastExcel::configured().data(users()).export_to_vec(Format::Csv)?;

    assert!(csv.starts_with(b"\xEF\xBB\xBF"));

    Ok(())
}

#[laravel::test(app = create)]
async fn download_answers_with_the_file_and_its_headers(app: Application) -> laravel::Result<()> {
    let _ = &app;
    for (name, format, content_type) in [
        (
            "users.xlsx",
            Format::Xlsx,
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
        (
            "users.ods",
            Format::Ods,
            "application/vnd.oasis.opendocument.spreadsheet",
        ),
        ("users.csv", Format::Csv, "text/csv; charset=utf-8"),
        (
            "users.data",
            Format::Xlsx,
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
    ] {
        let response = FastExcel::new().data(users()).download(name)?.into_response();

        assert_eq!(response.status(), 200, "{name}");
        assert_eq!(response.headers()["content-type"], content_type, "{name}");
        assert_eq!(
            response.headers()["content-disposition"],
            format!("attachment; filename=\"{name}\""),
            "{name}"
        );

        let bytes = body(response).await;
        let back = FastExcel::new().import(Input::bytes(bytes).format(format))?;
        assert_eq!(back.len(), 2, "{name}");
        assert_eq!(back[0].string("name"), "Şule", "{name}");
    }

    Ok(())
}

#[laravel::test(app = create)]
async fn download_keeps_unicode_file_names(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let response = FastExcel::new()
        .data(users())
        .download("Kullanıcılar.xlsx")?
        .into_response();
    let disposition = response.headers()["content-disposition"].to_str().unwrap().to_owned();

    assert!(disposition.starts_with("attachment;"));
    assert!(disposition.contains("filename*=UTF-8''"), "{disposition}");

    Ok(())
}

#[laravel::test(app = create)]
async fn download_reports_export_errors(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let sheets = laravel_fastexcel::SheetCollection::new()
        .sheet("a", users())
        .sheet("b", users());

    assert!(matches!(
        FastExcel::new().data(sheets).download("x.csv"),
        Err(Error::MultipleSheets(_))
    ));
    assert!(FastExcel::new().limit_columns("1A").download("x.xlsx").is_err());

    Ok(())
}

#[derive(serde::Deserialize, Validate)]
#[validate(anyone)]
struct ImportForm {
    #[validate(required)]
    sheet: UploadedFile,
}

async fn import_route(Valid(form): Valid<ImportForm>) -> laravel::Result<String> {
    let rows = FastExcel::configured().import(Input::upload(&form.sheet))?;

    Ok(rows.iter().map(|row| row.string("name")).collect::<Vec<_>>().join(","))
}

async fn export_route() -> laravel::Result<Download> {
    Ok(FastExcel::configured().data(users()).download("users.xlsx")?)
}

fn with_routes() -> Application {
    configure()
        .with_routing(|routing, _| {
            routing.routes(|route| {
                route.post("/import", import_route);
                route.get("/export", export_route);
            });
        })
        .create()
}

#[laravel::test(app = with_routes)]
async fn an_uploaded_spreadsheet_is_imported_in_any_format(app: Application) -> laravel::Result<()> {
    for (name, format) in [
        ("people.xlsx", Format::Xlsx),
        ("people.ods", Format::Ods),
        ("people.csv", Format::Csv),
        ("people.upload", Format::Xlsx),
    ] {
        let bytes = FastExcel::new().data(users()).export_to_vec(format)?;

        app.post("/import")
            .attach("sheet", Attachment::from_data(bytes, name))
            .await
            .assert_ok()
            .assert_see("Şule,John");
    }

    Ok(())
}

#[laravel::test(app = with_routes)]
async fn a_route_can_return_the_download(app: Application) -> laravel::Result<()> {
    let response = app.get("/export").await;

    response.assert_ok();
    response.assert_header("content-disposition", "attachment; filename=\"users.xlsx\"");

    Ok(())
}
