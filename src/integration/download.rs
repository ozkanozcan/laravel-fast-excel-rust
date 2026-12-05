use ::laravel::http::{Download, UploadedFile};

use crate::error::Result;
use crate::fastexcel::FastExcel;
use crate::format::Format;
use crate::input::Input;

impl FastExcel {
    /// Exports the data and returns it as a file download (`download`), for a handler to return. The format comes
    /// from the file name like in [`FastExcel::export`]: `csv` or `ods` by suffix, anything else xlsx.
    ///
    /// ```ignore
    /// async fn export(factory: Inject<FastExcelFactory>) -> laravel::Result<Download> {
    ///     let users = load_users().await?; // Vec<Row>
    ///
    ///     Ok(factory.make().data(users).download("users.xlsx")?)
    /// }
    /// ```
    ///
    /// The file is built in memory before the response starts. For millions of rows write to a file with
    /// [`FastExcel::export`] and answer with `laravel::http::File::download(path).delete_after_send()`.
    ///
    /// # Errors
    ///
    /// As [`FastExcel::export`].
    pub fn download(self, name: impl Into<String>) -> Result<Download> {
        let name = name.into();
        let format = Format::for_export(&name);
        let bytes = self.export_to_vec(format)?;

        Ok(Download::new(name, bytes).content_type(format.content_type()))
    }
}

impl Input<'static> {
    /// An uploaded file (`$request->file('sheet')`). The format comes from the name the user gave the file, else from
    /// the content.
    ///
    /// ```ignore
    /// let rows = FastExcel::configured().import(Input::upload(&form.sheet))?;
    /// ```
    #[must_use]
    pub fn upload(file: &UploadedFile) -> Self {
        let input = Self::path(file.path());

        match Format::from_name(file.client_name()) {
            Some(format) => input.format(format),
            None => input,
        }
    }
}
