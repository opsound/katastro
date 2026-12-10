use eframe::Frame;
use std::{
    future::Future,
    io,
    path::{Path, PathBuf},
    pin::Pin,
    process::Command,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogRequest {
    OpenGame,
    ExportGame { filename: String },
    EngineExecutable,
    EngineModel,
}
pub type DialogFuture = Pin<Box<dyn Future<Output = Option<PathBuf>>>>;

pub trait FileDialogs {
    fn start(&mut self, request: &DialogRequest, parent: &Frame) -> DialogFuture;

    fn reveal_in_finder(&mut self, path: PathBuf, done: Box<dyn FnOnce(io::Result<()>) + Send>) {
        std::thread::spawn(move || {
            let result = if cfg!(target_os = "macos") {
                reveal_with(Path::new("/usr/bin/open"), &path)
            } else {
                Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "Show in Finder requires macOS",
                ))
            };
            done(result);
        });
    }
}

pub struct NativeDialogs;

fn reveal_with(opener: &Path, path: &Path) -> io::Result<()> {
    let output = Command::new(opener)
        .arg("-R")
        .arg(std::path::absolute(path)?)
        .output()?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(io::Error::other(if stderr.trim().is_empty() {
        format!("Finder request failed ({})", output.status)
    } else {
        stderr.trim().to_owned()
    }))
}

impl FileDialogs for NativeDialogs {
    fn start(&mut self, request: &DialogRequest, parent: &Frame) -> DialogFuture {
        // A parented async dialog becomes an AppKit sheet. A synchronous panel's
        // runModal would reenter winit while it is handling the current UI event.
        let dialog = rfd::AsyncFileDialog::new().set_parent(parent);
        let (dialog, save) = match request {
            DialogRequest::OpenGame => (dialog.add_filter("Go game", &["sgf"]), false),
            DialogRequest::ExportGame { filename } => (
                dialog
                    .add_filter("Go game", &["sgf"])
                    .set_file_name(filename),
                true,
            ),
            DialogRequest::EngineExecutable => (dialog, false),
            DialogRequest::EngineModel => (dialog.add_filter("KataGo model", &["gz"]), false),
        };
        Box::pin(async move {
            let file = if save {
                dialog.save_file().await
            } else {
                dialog.pick_file().await
            };
            file.map(|file| file.path().to_path_buf())
        })
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn finder_selects_the_exact_original_as_one_argument() {
        let dir = tempfile::tempdir().unwrap();
        let opener = dir.path().join("open");
        fs::write(&opener, b"#!/bin/sh\nprintf '%s\\0' \"$@\" > \"$0.args\"\n").unwrap();
        fs::set_permissions(&opener, fs::Permissions::from_mode(0o755)).unwrap();
        let game = dir.path().join("round 1's $final & notes.sgf");
        fs::write(&game, b"(;SZ[9];B[cc])").unwrap();
        reveal_with(&opener, &game).unwrap();
        let arguments = fs::read(dir.path().join("open.args")).unwrap_or_default();
        assert_eq!(arguments, format!("-R\0{}\0", game.display()).as_bytes());
    }
}
