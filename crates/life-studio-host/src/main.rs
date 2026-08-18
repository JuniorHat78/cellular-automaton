#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

const MAX_REQUEST_BYTES: usize = 8 * 1024;
const HEARTBEAT_GRACE: Duration = Duration::from_secs(24);
const STARTUP_GRACE: Duration = Duration::from_secs(120);
const SECURITY_HEADERS: &str = concat!(
    "X-Content-Type-Options: nosniff\r\n",
    "Referrer-Policy: no-referrer\r\n",
    "Cross-Origin-Opener-Policy: same-origin\r\n",
    "Content-Security-Policy: default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; ",
    "worker-src 'self'; connect-src 'self'; img-src 'self' data:; object-src 'none'; ",
    "base-uri 'none'; frame-ancestors 'none'\r\n",
);

struct EmbeddedAsset {
    path: &'static str,
    bytes: &'static [u8],
}

include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

#[derive(Debug)]
struct Config {
    directory: Option<PathBuf>,
    port: u16,
    open_browser: bool,
    stay_open: bool,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Life Studio failed: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let config = parse_args(env::args().skip(1))?;
    if config.directory.is_none() && EMBEDDED_ASSETS.is_empty() {
        return Err("this development host has no embedded studio; pass --directory <dist>".into());
    }
    let directory = config
        .directory
        .as_deref()
        .map(Path::canonicalize)
        .transpose()
        .map_err(|error| format!("failed to resolve studio directory: {error}"))?;
    let listener = TcpListener::bind(SocketAddr::new(
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        config.port,
    ))
    .map_err(|error| format!("failed to bind the loopback server: {error}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|error| format!("failed to configure the loopback server: {error}"))?;
    let address = listener
        .local_addr()
        .map_err(|error| format!("failed to inspect the loopback server: {error}"))?;
    let url = format!("http://127.0.0.1:{}/", address.port());
    println!("Life Studio is available at {url}");

    if config.open_browser {
        open_browser(&url).map_err(|error| format!("failed to open a browser: {error}"))?;
    }

    let started = Instant::now();
    let mut last_heartbeat = None;
    loop {
        match listener.accept() {
            Ok((mut stream, peer)) => {
                if !peer.ip().is_loopback() {
                    continue;
                }
                if let Ok(heartbeat) = serve_connection(&mut stream, directory.as_deref())
                    && heartbeat
                {
                    last_heartbeat = Some(Instant::now());
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(20));
            }
            Err(error) => return Err(format!("loopback server failed: {error}")),
        }

        if !config.stay_open && directory.is_none() {
            let heartbeat_expired =
                last_heartbeat.is_some_and(|value| value.elapsed() > HEARTBEAT_GRACE);
            let never_connected = last_heartbeat.is_none() && started.elapsed() > STARTUP_GRACE;
            if heartbeat_expired || never_connected {
                break;
            }
        }
    }
    Ok(())
}

fn serve_connection(stream: &mut TcpStream, directory: Option<&Path>) -> std::io::Result<bool> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(4)))?;
    let mut buffer = [0_u8; MAX_REQUEST_BYTES + 1];
    let read = stream.read(&mut buffer)?;
    if read == 0 || read > MAX_REQUEST_BYTES {
        write_response(
            stream,
            413,
            "text/plain; charset=utf-8",
            b"Request too large",
            false,
        )?;
        return Ok(false);
    }
    let request = String::from_utf8_lossy(&buffer[..read]);
    let Some(request_line) = request.lines().next() else {
        write_response(
            stream,
            400,
            "text/plain; charset=utf-8",
            b"Bad request",
            false,
        )?;
        return Ok(false);
    };
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let raw_target = parts.next().unwrap_or_default();
    let target = clean_target(raw_target);

    if method == "POST" && target == Some("/__heartbeat") {
        write_response(stream, 204, "text/plain", b"", false)?;
        return Ok(true);
    }
    if method == "GET" && target == Some("/__health") {
        write_response(stream, 200, "text/plain; charset=utf-8", b"ok", false)?;
        return Ok(false);
    }
    if !matches!(method, "GET" | "HEAD") {
        write_response(
            stream,
            405,
            "text/plain; charset=utf-8",
            b"Method not allowed",
            false,
        )?;
        return Ok(false);
    }
    let Some(mut target) = target else {
        write_response(
            stream,
            400,
            "text/plain; charset=utf-8",
            b"Bad request",
            false,
        )?;
        return Ok(false);
    };
    if target == "/" {
        target = "/index.html";
    }

    let asset = if let Some(root) = directory {
        directory_asset(root, target)
    } else {
        embedded_asset(target)
    };
    match asset {
        Some(bytes) => write_response(stream, 200, content_type(target), &bytes, method == "HEAD")?,
        None => write_response(
            stream,
            404,
            "text/plain; charset=utf-8",
            b"Not found",
            method == "HEAD",
        )?,
    }
    Ok(false)
}

fn clean_target(target: &str) -> Option<&str> {
    let path = target.split(['?', '#']).next()?;
    if !path.starts_with('/')
        || path.contains("..")
        || path.contains('\\')
        || path.contains('%')
        || path.contains('\0')
    {
        return None;
    }
    Some(path)
}

fn directory_asset(root: &Path, target: &str) -> Option<Vec<u8>> {
    let relative = target.strip_prefix('/')?;
    let path = root.join(relative);
    let resolved = path.canonicalize().ok()?;
    if !resolved.starts_with(root) || !resolved.is_file() {
        return None;
    }
    fs::read(resolved).ok()
}

fn embedded_asset(target: &str) -> Option<Vec<u8>> {
    EMBEDDED_ASSETS
        .iter()
        .find(|asset| asset.path == target)
        .map(|asset| asset.bytes.to_vec())
}

fn write_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
    head_only: bool,
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Content Too Large",
        _ => "Error",
    };
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n{SECURITY_HEADERS}Connection: close\r\n\r\n",
        body.len()
    )?;
    if !head_only {
        stream.write_all(body)?;
    }
    stream.flush()
}

fn content_type(path: &str) -> &'static str {
    match Path::new(path).extension().and_then(|value| value.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") | Some("mjs") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("wgsl") => "text/plain; charset=utf-8",
        Some("json") | Some("map") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        _ => "application/octet-stream",
    }
}

fn parse_args(arguments: impl Iterator<Item = String>) -> Result<Config, String> {
    let mut config = Config {
        directory: None,
        port: 0,
        open_browser: true,
        stay_open: false,
    };
    let mut arguments = arguments.peekable();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--directory" => {
                config.directory = Some(PathBuf::from(
                    arguments.next().ok_or("--directory requires a path")?,
                ));
            }
            "--port" => {
                config.port = arguments
                    .next()
                    .ok_or("--port requires a number")?
                    .parse()
                    .map_err(|_| "--port must be between 0 and 65535")?;
            }
            "--no-open" => config.open_browser = false,
            "--stay-open" => config.stay_open = true,
            "--help" | "-h" => {
                println!(
                    "life-studio-host [--directory DIST] [--port PORT] [--no-open] [--stay-open]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown option '{other}'")),
        }
    }
    Ok(config)
}

fn open_browser(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        let firefox = Path::new(r"C:\Program Files\Mozilla Firefox\firefox.exe");
        if firefox.is_file() && Command::new(firefox).arg(url).spawn().is_ok() {
            return Ok(());
        }
        Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
            .map(|_| ())
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(url).spawn().map(|_| ())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open").arg(url).spawn().map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::{SECURITY_HEADERS, clean_target, content_type, parse_args};

    #[test]
    fn request_targets_reject_traversal_and_encoding() {
        assert_eq!(clean_target("/js/main.js?v=1"), Some("/js/main.js"));
        assert_eq!(clean_target("/../secret"), None);
        assert_eq!(clean_target("/%2e%2e/secret"), None);
        assert_eq!(clean_target("https://example.com"), None);
    }

    #[test]
    fn wasm_and_shader_mime_types_are_explicit() {
        assert_eq!(content_type("engine.wasm"), "application/wasm");
        assert_eq!(content_type("grid.wgsl"), "text/plain; charset=utf-8");
    }

    #[test]
    fn command_line_defaults_to_an_ephemeral_loopback_port() {
        let config = parse_args(std::iter::empty()).expect("defaults should parse");
        assert_eq!(config.port, 0);
        assert!(config.open_browser);
        assert!(!config.stay_open);
    }

    #[test]
    fn security_policy_allows_wasm_but_not_general_eval() {
        assert!(SECURITY_HEADERS.contains("'wasm-unsafe-eval'"));
        assert!(!SECURITY_HEADERS.contains(" 'unsafe-eval'"));
        assert!(SECURITY_HEADERS.contains("object-src 'none'"));
    }
}
