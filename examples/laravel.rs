//! Laravel Rust: the provider, the factory, a download handler and an upload handler.
//!
//! ```shell
//! FASTEXCEL_CSV_DELIMITER=';' cargo run --example laravel
//! ```
//!
//! In a real application the provider is registered in `src/app.rs`, and handlers look like `export` and `import`
//! below. This example boots a minimal application and shows the configured defaults.

use laravel::Application;
use laravel::http::{Download, UploadedFile};
use laravel::validation::{Valid, Validate};
use laravel_fastexcel::{FastExcel, FastExcelFactory, FastExcelServiceProvider, Format, Input, row};

/// `GET /users/export`: the PHP `(new FastExcel(User::all()))->download('users.xlsx')`.
#[allow(dead_code)]
async fn export() -> laravel::Result<Download> {
    let users = vec![
        row! { "id" => 1, "name" => "Jane" },
        row! { "id" => 2, "name" => "John" },
    ];

    Ok(FastExcel::configured().data(users).download("users.xlsx")?)
}

#[derive(serde::Deserialize, Validate)]
#[validate(anyone)]
#[allow(dead_code)]
struct ImportUsers {
    #[validate(required)]
    sheet: UploadedFile,
}

/// `POST /users/import`: reads an uploaded xlsx, csv or ods and answers with the number of rows.
#[allow(dead_code)]
async fn import(Valid(form): Valid<ImportUsers>) -> laravel::Result<String> {
    let rows = FastExcel::configured().import(Input::upload(&form.sheet))?;

    Ok(format!("{} rows", rows.len()))
}

#[tokio::main]
async fn main() -> laravel::Result<()> {
    let app = Application::configure()
        .with_providers(|providers| {
            providers.add(FastExcelServiceProvider);
        })
        .create();

    app.scope(async || {
        let factory = laravel::resolve::<FastExcelFactory>().await?;
        let csv = factory
            .make()
            .data(vec![row! { "id" => 1, "name" => "Jane" }])
            .export_to_vec(Format::Csv)?;

        println!("{}", String::from_utf8_lossy(&csv));

        Ok::<_, laravel::Error>(())
    })
    .await?;

    Ok(())
}
