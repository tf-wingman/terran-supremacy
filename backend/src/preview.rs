//! Standalone static releases on their own loopback port. Never mount this
//! router inside the control plane or expose the generated directory directly.
//!
//! The trusted outer page contains only a sandboxed frame. Use relative CSS,
//! classic scripts and SVG or inline image data. The opaque frame cannot use
//! storage or make backend requests. External modules would require allowing
//! a null CORS origin, so browsers block them. The server never runs builds.
mod browser;
pub use browser::browse;

use axum::{
    Router,
    extract::State,
    http::{HeaderMap, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use station::Id;
use std::{path::PathBuf, sync::Arc};

const SHELL: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Terran Supremacy · Project preview</title>
<style>html,body,iframe{display:block;width:100%;height:100%;margin:0;border:0}</style>
</head><body><iframe id="release" title="Project preview" sandbox="allow-scripts allow-forms" src="./index.html"></iframe></body></html>"#;
const HTML: &str = "text/html; charset=utf-8";

struct Preview {
    root: PathBuf,
    port: u16,
}

pub fn router(root: PathBuf, port: u16) -> Router {
    Router::new()
        .fallback(serve)
        .with_state(Arc::new(Preview { root, port }))
}

pub fn url(port: u16, project: Id, run: Id) -> String {
    format!("http://127.0.0.1:{port}/preview/{project}/{run}/")
}

/// Parse the raw URI exactly once. A release path has two canonical UUIDs
/// followed by an optional relative asset path. Never decode URL escapes here.
fn release(path: &str) -> Option<(Id, Id, &str)> {
    let mut parts = path.strip_prefix("/preview/")?.splitn(3, '/');
    let id = |s: &str| {
        let id = Id::parse_str(s).ok()?;
        (!id.is_nil() && id.to_string() == s).then_some(id)
    };
    let project = id(parts.next()?)?;
    let run = id(parts.next()?)?;
    let asset = parts.next()?;
    if !asset.is_empty()
        && asset.split('/').any(|part| {
            part.is_empty()
                || part.starts_with('.')
                || !part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-._+@[]()".contains(&b))
        })
    {
        return None;
    }
    Some((project, run, asset))
}

fn mime(asset: &str) -> Option<(&'static str, &'static str)> {
    Some(match asset.rsplit_once('.')?.1 {
        "html" => (HTML, "iframe"),
        "css" => ("text/css; charset=utf-8", "style"),
        "js" | "mjs" => ("text/javascript; charset=utf-8", "script"),
        "svg" => ("image/svg+xml", "image"),
        _ => return None,
    })
}

async fn serve(
    State(preview): State<Arc<Preview>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if method != Method::GET {
        return Err(StatusCode::METHOD_NOT_ALLOWED);
    }
    let host = format!("127.0.0.1:{}", preview.port);
    let origin = format!("http://{host}");
    if headers.get_all(header::HOST).iter().count() != 1
        || headers.get(header::HOST).is_none_or(|h| h != host.as_str())
        || headers
            .get_all(header::ORIGIN)
            .iter()
            .any(|h| h != origin.as_str())
    {
        return Err(StatusCode::FORBIDDEN);
    }
    let (project, run, asset) = release(uri.path()).ok_or(StatusCode::NOT_FOUND)?;
    let base = url(preview.port, project, run);
    let shell = asset.is_empty();
    let asset = if shell { "index.html" } else { asset };
    let (ty, target) = mime(asset).ok_or(StatusCode::NOT_FOUND)?;
    // Never execute generated HTML or SVG as a standalone document. Even a
    // sandboxed top-level document can otherwise navigate its own window.
    let destination = headers.get("Sec-Fetch-Dest").and_then(|v| v.to_str().ok());
    if !shell && destination != Some(target) {
        return Err(StatusCode::FORBIDDEN);
    }
    // Use the exact same descriptor-safe, size-limited source reader as the
    // code inspector. A release can contain only text, including SVG images.
    let source = asset.to_owned();
    let contents = tokio::task::spawn_blocking(move || {
        crate::release::file(&preview.root, project, run, &source)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|_| StatusCode::NOT_FOUND)?;
    // The frame's own policy controls all its subresources. The parent's
    // frame-src separately constrains navigations initiated inside the frame.
    // allow-forms lets JS receive submit events. form-action prevents posts.
    // The WebRTC directive adds protection on browsers that implement it.
    let (body, csp) = if shell {
        (
            SHELL.to_owned(),
            format!(
                "default-src 'none'; frame-src {base}; style-src 'unsafe-inline'; \
                 frame-ancestors 'none'; base-uri 'none'; form-action 'none'"
            ),
        )
    } else {
        (
            contents,
            format!(
                "sandbox allow-scripts allow-forms; default-src 'none'; \
                 script-src 'unsafe-inline' {base}; style-src 'unsafe-inline' {base}; \
                 img-src data: {base}; connect-src 'none'; worker-src 'none'; \
                 frame-ancestors 'self'; base-uri 'none'; form-action 'none'; webrtc 'block'"
            ),
        )
    };
    Ok(([
        ("Content-Type", ty),
        ("Cache-Control", "no-store"),
        ("Content-Security-Policy", &csp),
        ("X-Content-Type-Options", "nosniff"),
        ("X-DNS-Prefetch-Control", "off"),
        ("Permissions-Policy", "camera=(), microphone=(), geolocation=(), display-capture=(), usb=(), clipboard-read=(), clipboard-write=(), payment=(), serial=()"),
        ("Referrer-Policy", "no-referrer"),
        ("Cross-Origin-Opener-Policy", "same-origin"),
    ], body).into_response())
}

#[cfg(test)]
mod tests;
