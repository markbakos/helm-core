use axum::{
    Json, Router,
    extract::{Query, State},
    http::{StatusCode, Uri, header},
    middleware::{from_fn_with_state, map_response},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};

use crate::{
    api::{self, AppState},
    auth,
};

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

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/login", get(login))
        .nest("/api", api::router(&state))
        .fallback(ui)
        .layer(from_fn_with_state(state.guard.clone(), auth::check_request))
        .layer(map_response(no_store))
        .with_state(state)
}

/// Responses can carry session state or the login cookie; keep them out of shared caches.
async fn no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    response
}

#[derive(Deserialize)]
struct Login {
    token: String,
}

/// Exchanges the install token for an HttpOnly, same-site cookie, then drops it from the URL.
async fn login(State(state): State<AppState>, Query(login): Query<Login>) -> Response {
    if !state.guard.token_matches(&login.token) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let cookie = format!(
        "{}={}; HttpOnly; SameSite=Strict; Path=/; Max-Age=31536000",
        auth::COOKIE,
        login.token
    );
    ([(header::SET_COOKIE, cookie)], Redirect::to("/")).into_response()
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

    const TOKEN: &str = "test-token";

    fn test_state() -> AppState {
        let data_dir =
            std::env::temp_dir().join(format!("helm-core-server-{}", std::process::id()));
        std::fs::create_dir_all(&data_dir).unwrap();
        AppState {
            guard: auth::Guard::new(TOKEN.into(), 7777),
            store: std::sync::Arc::new(
                crate::store::Store::load(&data_dir, data_dir.clone()).unwrap(),
            ),
            sessions: crate::sessions::Manager::load(&data_dir).unwrap(),
            exe: "helm-core".into(),
            port: 7777,
            data_dir,
        }
    }

    async fn send(
        request: axum::http::request::Builder,
    ) -> (StatusCode, axum::http::HeaderMap, String) {
        let app = router(test_state());
        let response = app
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let (status, headers) = (response.status(), response.headers().clone());
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, headers, String::from_utf8_lossy(&body).into_owned())
    }

    fn get_local(path: &str) -> axum::http::request::Builder {
        Request::get(path).header(header::HOST, "127.0.0.1:7777")
    }

    #[tokio::test]
    async fn health_reports_name_and_version() {
        let (status, _, body) = send(get_local("/health")).await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains(env!("CARGO_PKG_VERSION")) && body.contains("helm-core"));
    }

    #[tokio::test]
    async fn missing_asset_is_not_found() {
        assert_eq!(
            send(get_local("/assets/missing.js")).await.0,
            StatusCode::NOT_FOUND
        );
    }

    #[tokio::test]
    async fn foreign_host_is_rejected_even_for_public_routes() {
        let request = Request::get("/health").header(header::HOST, "evil.example:7777");
        assert_eq!(send(request).await.0, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn foreign_origin_is_rejected() {
        let request = get_local("/health").header(header::ORIGIN, "http://evil.example");
        assert_eq!(send(request).await.0, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn api_requires_the_token() {
        assert_eq!(
            send(get_local("/api/session")).await.0,
            StatusCode::UNAUTHORIZED
        );
        let wrong = get_local("/api/session").header(header::AUTHORIZATION, "Bearer nope");
        assert_eq!(send(wrong).await.0, StatusCode::UNAUTHORIZED);
        let bearer =
            get_local("/api/session").header(header::AUTHORIZATION, format!("Bearer {TOKEN}"));
        assert_eq!(send(bearer).await.0, StatusCode::NO_CONTENT);
        let cookie = get_local("/api/session")
            .header(header::COOKIE, format!("x=1; {}={TOKEN}", auth::COOKIE));
        assert_eq!(send(cookie).await.0, StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn login_sets_a_strict_http_only_cookie_for_the_right_token_only() {
        let (status, headers, _) = send(get_local(&format!("/login?token={TOKEN}"))).await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        let cookie = headers[header::SET_COOKIE].to_str().unwrap();
        assert!(
            cookie.contains("HttpOnly")
                && cookie.contains("SameSite=Strict")
                && cookie.contains("Max-Age=")
        );
        assert_eq!(
            send(get_local("/login?token=wrong")).await.0,
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test]
    async fn responses_are_not_cached() {
        let (_, headers, _) = send(get_local("/health")).await;
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    }
}
