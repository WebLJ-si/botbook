//! Embedded mobile-first Web UI served with strict security headers and zero external dependencies.
use axum::{
    Router,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use ring::digest;
use std::sync::OnceLock;

const INDEX_HTML: &str = include_str!("../../../web/index.html");
const APP_CSS: &str = include_str!("../../../web/app.css");
const APP_JS: &str = include_str!("../../../web/app.js");

const CSP: &str = "default-src 'self'; style-src 'self' 'unsafe-inline'; script-src 'self'; img-src 'self' data:; connect-src 'self'; frame-src blob: data: 'self'; frame-ancestors 'none'; base-uri 'none'";

/// Agent dashboards run their own code, which the page policy above forbids. They run in this
/// separate document instead: an opaque origin with no access to the page and no web requests.
// shortcut: no content policy stops WebRTC in current Chromium; acceptable while only
// administrators write dashboard code, revisit before anything else may write it.
const DASHBOARD_CSP: &str = "sandbox allow-scripts; default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'self'";

/// Holds no data: the page which frames it posts the dashboard document in.
const DASHBOARD_FRAME: &str = r#"<!doctype html><meta charset="utf-8"><script>
addEventListener("message", function load(event) {
  if (event.source !== parent || !event.data || typeof event.data.dashboard !== "string") return;
  removeEventListener("message", load);
  document.open();
  document.write(event.data.dashboard);
  document.close();
});
parent.postMessage("botbook-dashboard-ready", "*");
</script>"#;

fn static_asset(content_type: &'static str, body: &'static str) -> Response {
    let mut response = (StatusCode::OK, body).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CSP),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    response
}

/// A cache in front of Botbook (a CDN, for example) may keep scripts for hours, so each build
/// asks for them at a new address.
fn page() -> &'static str {
    static PAGE: OnceLock<String> = OnceLock::new();
    PAGE.get_or_init(|| {
        let version = |body: &str| -> String {
            let hash = digest::digest(&digest::SHA256, body.as_bytes());
            hash.as_ref()
                .iter()
                .take(6)
                .map(|b| format!("{b:02x}"))
                .collect()
        };
        INDEX_HTML
            .replace(
                "\"/app.css\"",
                &format!("\"/app.css?v={}\"", version(APP_CSS)),
            )
            .replace("\"/app.js\"", &format!("\"/app.js?v={}\"", version(APP_JS)))
    })
}

async fn index() -> Response {
    static_asset("text/html; charset=utf-8", page())
}

async fn css() -> Response {
    static_asset("text/css; charset=utf-8", APP_CSS)
}

async fn js() -> Response {
    static_asset("application/javascript; charset=utf-8", APP_JS)
}

async fn dashboard_frame() -> Response {
    let mut response = static_asset("text/html; charset=utf-8", DASHBOARD_FRAME);
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(DASHBOARD_CSP),
    );
    headers.insert("x-dns-prefetch-control", HeaderValue::from_static("off"));
    response
}

pub(super) fn router() -> Router<super::ApiState> {
    Router::new()
        .route("/", get(index))
        .route("/index.html", get(index))
        .route("/app.css", get(css))
        .route("/app.js", get(js))
        // Under /v1 so that the gateway always forwards it here, never to an installed UI folder.
        .route("/v1/ui/dashboard-frame", get(dashboard_frame))
}

#[cfg(test)]
mod tests {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode, header},
    };
    use botbook_core::Secret;
    use botbook_store::Store;
    use serde_json::Value;
    use tower::ServiceExt;

    #[tokio::test]
    async fn web_ui_assets_are_served_with_csp_and_qwen3_presets_require_auth() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org, token) = store
            .bootstrap("UiOrg", "owner", &Secret::new("ui test password".into()))
            .unwrap();
        let app = crate::router(store);

        for (path, expected_ct, needle) in [
            ("/", "text/html; charset=utf-8", "Botbook"),
            ("/app.css", "text/css; charset=utf-8", ".tpm-pill"),
            (
                "/app.js",
                "application/javascript; charset=utf-8",
                "Qwen3-Coder-30B-A3B-Instruct-Q5_K_M",
            ),
        ] {
            let res = app
                .clone()
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK, "{path}");
            assert_eq!(
                res.headers()
                    .get(header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok()),
                Some(expected_ct)
            );
            assert!(res.headers().contains_key(header::CONTENT_SECURITY_POLICY));
            let body = to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
            let text = std::str::from_utf8(&body).unwrap();
            assert!(text.contains(needle), "{path} missing {needle}");
        }

        let page = super::page();
        for asset in ["\"/app.css?v=", "\"/app.js?v="] {
            assert!(page.contains(asset), "{asset}");
        }

        // Dashboard code may run only in its own frame: opaque origin, no requests out. The page
        // itself still refuses inline scripts.
        let frame = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/ui/dashboard-frame")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(frame.status(), StatusCode::OK);
        let policy = frame.headers()[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap();
        assert!(policy.starts_with("sandbox allow-scripts; default-src 'none';"));
        assert!(!policy.contains("allow-same-origin") && !policy.contains("connect-src"));
        assert!(super::CSP.contains("script-src 'self';"));

        let presets_path = format!("/v1/orgs/{org}/models/presets");
        let unauth = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(&presets_path)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

        let authed = app
            .oneshot(
                Request::builder()
                    .uri(&presets_path)
                    .header("authorization", format!("Bearer {}", token.expose()))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(authed.status(), StatusCode::OK);
        let body = to_bytes(authed.into_body(), 64 * 1024).await.unwrap();
        let json: Value = serde_json::from_slice(&body).unwrap();
        let presets = json.as_array().unwrap();
        assert!(
            presets
                .iter()
                .any(|p| p["model"] == "Qwen3-Coder-30B-A3B-Instruct-Q5_K_M")
        );
        assert!(presets.iter().any(|p| p["model"] == "Qwen3.6-35B-A3B"));
    }
}
