//! Standalone static releases on their own loopback port. Never mount this
//! router inside the control plane or expose the generated directory directly.
//!
//! The trusted outer page contains only a sandboxed frame. Relative scripts,
//! styles and images work. Storage, backend calls, popups and form submissions
//! are disabled. The server never runs build commands or starts project code.
use axum::{
    Router,
    extract::State,
    http::{HeaderMap, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use rustix::fs::{CWD, Mode, OFlags, ResolveFlags, openat2};
use station::Id;
use std::{fs::File, io::Read, os::unix::fs::MetadataExt, path::Path, path::PathBuf, sync::Arc};

const SHELL: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Terran Supremacy · Project preview</title>
<style>html,body,iframe{display:block;width:100%;height:100%;margin:0;border:0}</style>
</head><body><iframe id="release" title="Project preview" sandbox="allow-scripts allow-forms" src="./index.html"></iframe></body></html>"#;
const HTML: &str = "text/html; charset=utf-8";
const MAX_ASSET: u64 = 8 * 1024 * 1024;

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

fn mime(asset: &str) -> Option<&'static str> {
    Some(match asset.rsplit_once('.')?.1 {
        "html" => HTML,
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        _ => return None,
    })
}

/// Pin the directory and open the file in one kernel-enforced resolution.
/// A canonicalize-then-read sequence would race local edits to parent paths.
fn read(root: &Path, relative: &str) -> Option<Vec<u8>> {
    let dir = openat2(
        CWD,
        root,
        OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS,
    )
    .ok()?;
    let descriptor = openat2(
        dir,
        relative,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV,
    )
    .ok()?;
    let file = File::from(descriptor);
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.nlink() != 1 || metadata.len() > MAX_ASSET {
        return None;
    }
    let mut data = Vec::with_capacity(metadata.len() as usize);
    file.take(MAX_ASSET + 1).read_to_end(&mut data).ok()?;
    (data.len() as u64 <= MAX_ASSET).then_some(data)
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
    if headers.get(header::HOST).is_none_or(|h| h != host.as_str())
        || headers
            .get(header::ORIGIN)
            .is_some_and(|h| h != format!("http://{host}").as_str())
    {
        return Err(StatusCode::FORBIDDEN);
    }
    let (project, run, asset) = release(uri.path()).ok_or(StatusCode::NOT_FOUND)?;
    let base = url(preview.port, project, run);
    let shell = asset.is_empty();
    let asset = if shell { "index.html" } else { asset };
    let ty = mime(asset).ok_or(StatusCode::NOT_FOUND)?;
    // Never execute generated HTML or SVG as a standalone document. Even a
    // sandboxed top-level document can otherwise navigate its own window.
    let destination = headers.get("Sec-Fetch-Dest").and_then(|v| v.to_str().ok());
    if !shell
        && if ty == HTML {
            destination != Some("iframe")
        } else {
            !matches!(destination, Some("image" | "style" | "script" | "font"))
        }
    {
        return Err(StatusCode::FORBIDDEN);
    }
    let relative = format!("{project}/{run}/{asset}");
    let bytes = tokio::task::spawn_blocking(move || read(&preview.root, &relative))
        .await
        .ok()
        .flatten()
        .ok_or(StatusCode::NOT_FOUND)?;
    // The frame's own policy controls all its subresources. The parent's
    // frame-src separately constrains navigations initiated inside the frame.
    // allow-forms lets JS receive submit events. form-action prevents posts.
    let (body, csp) = if shell {
        (
            SHELL.as_bytes().to_vec(),
            format!(
                "default-src 'none'; frame-src {base}; style-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'"
            ),
        )
    } else {
        (
            bytes,
            format!(
                "sandbox allow-scripts allow-forms; default-src 'none'; script-src 'unsafe-inline' {base}; style-src 'unsafe-inline' {base}; img-src data: {base}; font-src {base}; connect-src 'none'; worker-src 'none'; frame-ancestors 'self'; base-uri 'none'; form-action 'none'"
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
