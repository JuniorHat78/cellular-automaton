use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};

const WASM_BINDGEN_VERSION: &str = "0.2.127";

fn main() {
    if let Err(error) = run() {
        eprintln!("viewer task failed: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let root = workspace_root()?;
    let mut arguments = env::args().skip(1);
    match arguments.next().as_deref() {
        Some("viewer") => viewer(&root, arguments.collect()),
        Some("build-studio") => build_studio(&root),
        Some("help") | Some("--help") | Some("-h") | None => {
            println!("cargo viewer [--no-open] [--port PORT] [--stay-open]");
            println!("cargo run -p xtask -- build-studio");
            Ok(())
        }
        Some(other) => Err(format!("unknown task '{other}'")),
    }
}

fn viewer(root: &Path, host_arguments: Vec<String>) -> Result<(), String> {
    build_studio(root)?;
    let mut command = Command::new("cargo");
    command
        .current_dir(root)
        .args(["run", "-p", "life-studio-host", "--", "--directory"])
        .arg(root.join("apps/studio/dist"))
        .args(host_arguments);
    run_command(&mut command, "start the studio host")
}

fn build_studio(root: &Path) -> Result<(), String> {
    ensure_wasm_target(root)?;
    ensure_node_modules(root)?;
    let wasm_bindgen = ensure_wasm_bindgen(root)?;

    run_command(
        Command::new("cargo").current_dir(root).args([
            "build",
            "-p",
            "life-wasm",
            "--target",
            "wasm32-unknown-unknown",
            "--profile",
            "web-release",
        ]),
        "compile the Rust WASM engine",
    )?;
    let output = root.join("target/wasm-bindgen");
    std::fs::create_dir_all(&output)
        .map_err(|error| format!("failed to create wasm-bindgen output: {error}"))?;
    run_command(
        Command::new(&wasm_bindgen)
            .current_dir(root)
            .arg(root.join("target/wasm32-unknown-unknown/web-release/life_wasm.wasm"))
            .args(["--target", "web", "--out-dir"])
            .arg(&output)
            .args(["--out-name", "life_wasm"]),
        "generate the browser WASM bindings",
    )?;
    run_command(
        npm_command()
            .current_dir(root.join("apps/studio"))
            .args(["run", "build"]),
        "compile the studio assets",
    )
}

fn ensure_wasm_target(root: &Path) -> Result<(), String> {
    let output = Command::new("rustup")
        .current_dir(root)
        .args(["target", "list", "--installed"])
        .output()
        .map_err(|error| format!("failed to inspect Rust targets: {error}"))?;
    if !output.status.success() {
        return Err("rustup target list failed".into());
    }
    if !String::from_utf8_lossy(&output.stdout)
        .lines()
        .any(|value| value.trim() == "wasm32-unknown-unknown")
    {
        run_command(
            Command::new("rustup").current_dir(root).args([
                "target",
                "add",
                "wasm32-unknown-unknown",
            ]),
            "install the Rust WASM target",
        )?;
    }
    Ok(())
}

fn ensure_node_modules(root: &Path) -> Result<(), String> {
    if root.join("apps/studio/node_modules/typescript").is_dir() {
        return Ok(());
    }
    run_command(
        npm_command()
            .current_dir(root.join("apps/studio"))
            .arg("ci"),
        "install pinned studio development dependencies",
    )
}

fn ensure_wasm_bindgen(root: &Path) -> Result<PathBuf, String> {
    let triple = host_asset_triple()?;
    let executable = if cfg!(windows) {
        "wasm-bindgen.exe"
    } else {
        "wasm-bindgen"
    };
    let tool_directory = root
        .join(".tools")
        .join(format!("wasm-bindgen-{WASM_BINDGEN_VERSION}-{triple}"));
    let tool = tool_directory.join(executable);
    if tool.is_file() {
        return Ok(tool);
    }

    let download_directory = root.join(".tools/wasm-bindgen-download");
    std::fs::create_dir_all(&download_directory)
        .map_err(|error| format!("failed to create tool download directory: {error}"))?;
    let archive_name = format!("wasm-bindgen-{WASM_BINDGEN_VERSION}-{triple}.tar.gz");
    run_command(
        Command::new("gh")
            .current_dir(root)
            .args([
                "release",
                "download",
                WASM_BINDGEN_VERSION,
                "-R",
                "wasm-bindgen/wasm-bindgen",
                "-p",
                &archive_name,
                "-p",
                &format!("{archive_name}.sha256sum"),
                "--clobber",
                "-D",
            ])
            .arg(&download_directory),
        "download the official wasm-bindgen release",
    )?;
    verify_checksum(&download_directory.join(&archive_name))?;
    run_command(
        Command::new("tar")
            .current_dir(root)
            .args(["-xzf"])
            .arg(download_directory.join(&archive_name))
            .args(["-C"])
            .arg(root.join(".tools")),
        "extract wasm-bindgen",
    )?;
    if !tool.is_file() {
        return Err(format!(
            "wasm-bindgen was not found after extraction at {}",
            tool.display()
        ));
    }
    Ok(tool)
}

fn verify_checksum(archive: &Path) -> Result<(), String> {
    let checksum_file = archive.with_file_name(format!(
        "{}.sha256sum",
        archive
            .file_name()
            .and_then(|value| value.to_str())
            .ok_or("invalid archive name")?
    ));
    let expected = std::fs::read_to_string(&checksum_file)
        .map_err(|error| format!("failed to read checksum: {error}"))?
        .split_whitespace()
        .next()
        .ok_or("checksum file was empty")?
        .to_ascii_lowercase();

    #[cfg(windows)]
    let output = Command::new("certutil")
        .args(["-hashfile"])
        .arg(archive)
        .arg("SHA256")
        .output()
        .map_err(|error| format!("failed to calculate checksum: {error}"))?;
    #[cfg(not(windows))]
    let output = Command::new("sha256sum")
        .arg(archive)
        .output()
        .map_err(|error| format!("failed to calculate checksum: {error}"))?;
    if !output.status.success() {
        return Err("checksum utility failed".into());
    }
    let text = String::from_utf8_lossy(&output.stdout).to_ascii_lowercase();
    if !text.contains(&expected) {
        return Err("downloaded wasm-bindgen archive failed SHA-256 verification".into());
    }
    Ok(())
}

fn host_asset_triple() -> Result<&'static str, String> {
    match (env::consts::OS, env::consts::ARCH) {
        ("windows", "x86_64") => Ok("x86_64-pc-windows-msvc"),
        ("linux", "x86_64") => Ok("x86_64-unknown-linux-musl"),
        ("linux", "aarch64") => Ok("aarch64-unknown-linux-gnu"),
        ("macos", "x86_64") => Ok("x86_64-apple-darwin"),
        ("macos", "aarch64") => Ok("aarch64-apple-darwin"),
        (os, architecture) => Err(format!(
            "no prebuilt wasm-bindgen tool for {os}/{architecture}"
        )),
    }
}

fn workspace_root() -> Result<PathBuf, String> {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "xtask must live directly below the workspace root".into())
}

fn npm_command() -> Command {
    if cfg!(windows) {
        Command::new("npm.cmd")
    } else {
        Command::new("npm")
    }
}

fn run_command(command: &mut Command, description: &str) -> Result<(), String> {
    println!("→ {description}");
    let status = command
        .status()
        .map_err(|error| format!("failed to {description}: {error}"))?;
    ensure_success(status, description)
}

fn ensure_success(status: ExitStatus, description: &str) -> Result<(), String> {
    if status.success() {
        Ok(())
    } else {
        Err(format!("failed to {description} (exit {status})"))
    }
}
