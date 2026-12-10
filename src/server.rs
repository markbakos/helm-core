use axum::{
    Json, Router,
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::get,
};
use rust_embed::RustEmbed;
use serde::Serialize;

/// The built UI (`ui/dist`) is compiled into release binaries; debug builds read it from disk.
#[derive(RustEmbed)]
#[folder = "ui/dist"]
#[allow_missing = true]
struct Ui;

#[derive(Serialize)]
struct Health {
    name: &'static str,
    version: &'static str,
}

pub fn router() -> Router {
    Router::new().route("/health", get(health)).fallback(ui)
}

async fn health() -> Json<Health> {
    Json(Health {
        name: env!("CARGO_PKG_NAME"),
        version: env!("CARGO_PKG_VERSION"),
    })
}

async fn ui(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    // Unknown paths get index.html so client-side routes survive a reload; missing assets stay 404.
    let file = Ui::get(if path.is_empty() { "index.html" } else { path }).or_else(|| {
        (!path.contains('.'))
            .then(|| Ui::get("index.html"))
            .flatten()
    });
    match file {
        Some(file) => (
            [(header::CONTENT_TYPE, file.metadata.mimetype().to_string())],
            file.data,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    async fn get_path(path: &str) -> (StatusCode, String) {
        let response = router()
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    #[tokio::test]
    async fn health_reports_name_and_version() {
        let (status, body) = get_path("/health").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains(env!("CARGO_PKG_VERSION")) && body.contains("helm-core"));
    }

    #[tokio::test]
    async fn missing_asset_is_not_found() {
        assert_eq!(
            get_path("/assets/missing.js").await.0,
            StatusCode::NOT_FOUND
        );
    }
}
