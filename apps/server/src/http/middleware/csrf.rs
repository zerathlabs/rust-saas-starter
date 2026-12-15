use axum::{
    Json,
    extract::{Request, State},
    http::{Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::{
    error::{ErrorDetail, ErrorResponse},
    http::cookie::SESSION_COOKIE_NAME,
    state::AppState,
};

fn csrf_forbidden(message: &str) -> Response {
    let body = Json(ErrorResponse {
        status: false,
        error: ErrorDetail {
            code: "CSRF_BLOCKED".into(),
            message: message.into(),
            errors: None,
        },
    });
    (StatusCode::FORBIDDEN, body).into_response()
}

fn header_str<'a>(req: &'a Request, name: &str) -> Option<&'a str> {
    req.headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn extract_origin(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let scheme_end = trimmed.find("://")?;
    let after_scheme = &trimmed[scheme_end + 3..];
    if after_scheme.is_empty() {
        return None;
    }
    let host_end = after_scheme
        .find(['/', '?', '#'])
        .unwrap_or(after_scheme.len());
    let origin = &trimmed[..scheme_end + 3 + host_end];
    if origin.len() <= scheme_end + 3 {
        return None;
    }
    Some(origin.to_ascii_lowercase())
}

fn is_trusted_origin(origin: &str, allowed_origins: &str) -> bool {
    let normalized = origin.trim().to_ascii_lowercase();
    allowed_origins
        .split(',')
        .any(|entry| extract_origin(entry).is_some_and(|allowed| allowed == normalized))
}

/// Blocks cross-site form navigations (login CSRF) and cookie-authenticated
/// cross-site mutations using Fetch Metadata headers with Origin/Referer fallback.
pub async fn csrf_middleware(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let is_mutating = matches!(
        *req.method(),
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    );

    if !is_mutating {
        return next.run(req).await;
    }

    let sec_fetch_site = header_str(&req, "sec-fetch-site");
    let sec_fetch_mode = header_str(&req, "sec-fetch-mode");

    if sec_fetch_site.is_some_and(|s| s.eq_ignore_ascii_case("cross-site"))
        && sec_fetch_mode.is_some_and(|m| m.eq_ignore_ascii_case("navigate"))
    {
        return csrf_forbidden("Cross-site navigation request blocked by CSRF policy.");
    }

    let has_session_cookie = req
        .headers()
        .get(header::COOKIE)
        .and_then(|val| val.to_str().ok())
        .is_some_and(|cookie_header| {
            cookie_header.split(';').any(|part| {
                let name = part.split('=').next().map(str::trim).unwrap_or("");
                name == SESSION_COOKIE_NAME
            })
        });

    if !has_session_cookie {
        return next.run(req).await;
    }

    if sec_fetch_site.is_some_and(|site| site.eq_ignore_ascii_case("cross-site")) {
        return csrf_forbidden("Cross-site request blocked by CSRF policy.");
    }

    if sec_fetch_site.is_none() && state.config.cors_origin != "*" {
        let request_origin = header_str(&req, "origin")
            .and_then(extract_origin)
            .or_else(|| header_str(&req, "referer").and_then(extract_origin));

        match request_origin {
            Some(origin) if is_trusted_origin(&origin, &state.config.cors_origin) => {}
            _ => {
                return csrf_forbidden(
                    "Untrusted or missing Origin/Referer blocked by CSRF policy.",
                );
            }
        }
    }

    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_and_matches_origins() {
        assert_eq!(
            extract_origin("https://App.Example.com/settings?id=1"),
            Some("https://app.example.com".to_string())
        );
        assert_eq!(extract_origin("invalid"), None);
        assert!(is_trusted_origin(
            "https://app.example.com",
            "http://localhost:3000, https://app.example.com"
        ));
        assert!(!is_trusted_origin(
            "https://evil.example.com",
            "http://localhost:3000, https://app.example.com"
        ));
    }
}
