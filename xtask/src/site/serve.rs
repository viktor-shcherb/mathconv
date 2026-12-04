//! `cargo xtask site --serve`: serves the built site on a local port, as
//! GitHub Pages serves it.

use std::fs;
use std::io::{BufRead, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path};

use crate::Error;

/// Serves the built site on `127.0.0.1:port` until interrupted.
pub fn serve(out: &Path, port: u16) -> Result<(), Error> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    eprintln!(
        "site: serving {} at http://127.0.0.1:{port}/",
        out.display()
    );
    for stream in listener.incoming() {
        if let Err(error) = respond(out, stream?) {
            eprintln!("site: {error}");
        }
    }
    Ok(())
}

/// Answers one request: the file at its path, `index.html` for a
/// directory, or `404.html` with status 404.
fn respond(out: &Path, mut stream: TcpStream) -> Result<(), Error> {
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line)?;
    let target = line.split_whitespace().nth(1).unwrap_or("/");
    let path = target.split(['?', '#']).next().unwrap_or("/");
    let relative = Path::new(path.trim_start_matches('/'));
    let safe = relative
        .components()
        .all(|component| matches!(component, Component::Normal(_)));
    let mut file = out.join(relative);
    if file.is_dir() {
        // A directory is addressed with its trailing slash, as GitHub
        // Pages redirects, so that the page's relative addresses work.
        if safe && !path.ends_with('/') {
            let header = format!(
                "HTTP/1.1 301 Moved Permanently\r\nLocation: {path}/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            stream.write_all(header.as_bytes())?;
            return Ok(());
        }
        file = file.join("index.html");
    }
    let (status, file) = if safe && file.is_file() {
        ("200 OK", file)
    } else {
        ("404 Not Found", out.join("404.html"))
    };
    let body = fs::read(&file)?;
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        content_type(&file),
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(&body)?;
    Ok(())
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("json") => "application/json",
        Some("xml") => "application/xml",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}
