//! The bundled template is written to a private random directory, so a template planted in advance
//! cannot be rendered; it is re-checked before every render.

use std::hash::{BuildHasher, RandomState};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::{env, fs, process};

use typst_laravel::Typst;

use super::TEMPLATE;

/// The template's name inside its own Typst root.
pub(crate) const NAME: &str = "invoice";

struct Bundled {
    root: PathBuf,
    typst: Typst,
}

static BUNDLED: OnceLock<Bundled> = OnceLock::new();
/// Serializes creating the directory and rewriting the file.
static WRITING: Mutex<()> = Mutex::new(());

/// A renderer whose root holds the bundled template, as written in this crate.
pub(crate) fn renderer() -> io::Result<&'static Typst> {
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let bundled = if let Some(bundled) = BUNDLED.get() {
        bundled
    } else {
        let root = private_directory()?;
        BUNDLED.get_or_init(|| Bundled {
            typst: Typst::new(&root),
            root,
        })
    };
    ensure_template(&bundled.root)?;
    Ok(&bundled.typst)
}

/// Recreates the directory or the file when a temp cleaner or anyone else removed or edited them.
fn ensure_template(root: &Path) -> io::Result<()> {
    if !root.is_dir() {
        create_private(root)?;
    }
    let path = root.join(format!("{NAME}.typ"));
    if fs::read_to_string(&path).ok().as_deref() != Some(TEMPLATE) {
        fs::write(&path, TEMPLATE)?;
    }
    Ok(())
}

fn private_directory() -> io::Result<PathBuf> {
    let random = RandomState::new();
    for attempt in 0_u32..16 {
        let name = format!(
            "facturx-laravel-rust-{}-{:016x}",
            process::id(),
            random.hash_one(attempt)
        );
        let dir = env::temp_dir().join(name);
        match create_private(&dir) {
            Ok(()) => return Ok(dir),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        ErrorKind::AlreadyExists,
        "no free directory name for the bundled template",
    ))
}

/// Creates the directory, failing when it exists, readable by its owner only on Unix.
fn create_private(dir: &Path) -> io::Result<()> {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)
}
