use axum::http::header::{
    CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS,
};
use axum::response::{IntoResponse, Response};

use crate::{FileType, OpenedFile};

/// A file for the page to draw small. The browser never opens it as a page of the site.
pub struct FilePreview {
    pub file_type: FileType,
    pub file: OpenedFile,
}

impl IntoResponse for FilePreview {
    fn into_response(self) -> Response {
        let headers = [
            (CONTENT_TYPE, self.file_type.as_str().to_string()),
            (CONTENT_LENGTH, self.file.size.to_string()),
            (CONTENT_DISPOSITION, "attachment".into()),
            (X_CONTENT_TYPE_OPTIONS, "nosniff".into()),
            (CACHE_CONTROL, "no-store".into()),
        ];
        (headers, self.file.body).into_response()
    }
}
