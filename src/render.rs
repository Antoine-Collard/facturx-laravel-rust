//! Renders the invoice template with Typst, in-process: a PDF/A-3b, or a PNG of its first page.
//!
//! Adapted from `typst-laravel` 0.2.0 (<https://github.com/doganarif/typst-laravel>), so the
//! package follows each release of Laravel Rust without waiting on it. Only the rendering this
//! package needs is kept: the Factur-X XML is embedded by `en16931-formats`.
//!
//! The code it comes from is under this license:
//!
//! > MIT License
//! >
//! > Copyright (c) 2026 Arif Dogan
//! >
//! > Permission is hereby granted, free of charge, to any person obtaining a copy of this software
//! > and associated documentation files (the "Software"), to deal in the Software without
//! > restriction, including without limitation the rights to use, copy, modify, merge, publish,
//! > distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
//! > Software is furnished to do so, subject to the following conditions:
//! >
//! > The above copyright notice and this permission notice shall be included in all copies or
//! > substantial portions of the Software.
//! >
//! > THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
//! > BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
//! > NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
//! > DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! > OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use ciborium::Value as Cbor;
use laravel::time::{SignedDuration, ZonedDateTime};
use serde::Serialize;
use serde_json::Value as Json;
use typst::diag::{FileError, FileResult, PackageError, SourceDiagnostic};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World, WorldExt};
use typst_kit::files::{FileLoader, FileStore, FsRoot};
use typst_kit::fonts::{FontStore, embedded, scan};
use typst_layout::PagedDocument;
use typst_pdf::{PdfOptions, PdfStandard, PdfStandards, Timestamp};
use typst_render::RenderOptions;

/// Renders Typst templates: the templates and fonts of a directory, each template reading the data
/// it is rendered with from `data.cbor`.
pub struct Typst(Mode);

enum Mode {
    Live(Arc<Engine>),
    Fake(Mutex<Vec<(String, Json)>>),
}

impl Typst {
    /// A renderer for the templates and fonts in `root`, such as the application's
    /// `resources/pdf`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self(Mode::Live(Arc::new(Engine::new(root.into()))))
    }

    /// A renderer for tests, which records what it is asked to render and returns no bytes.
    #[must_use]
    pub fn fake() -> Self {
        Self(Mode::Fake(Mutex::default()))
    }

    /// Renders `template` to a PDF/A-3b, with `data` as its `data.cbor`. Dots in the name are
    /// directories: `facturx.invoice` is `facturx/invoice.typ`.
    ///
    /// # Errors
    ///
    /// When `data` cannot be serialized, or the template does not compile: each failure as
    /// `file:line:column: message`.
    pub async fn archival(
        &self,
        template: &str,
        data: &impl Serialize,
    ) -> laravel::Result<Vec<u8>> {
        self.render(template, data, Format::Archival).await
    }

    /// Renders the first page of `template` to a PNG, at two pixels per point.
    ///
    /// # Errors
    ///
    /// As [`archival`](Self::archival).
    pub async fn png(&self, template: &str, data: &impl Serialize) -> laravel::Result<Vec<u8>> {
        self.render(template, data, Format::Png).await
    }

    /// Asserts that a [`fake`](Self::fake) rendered `template` with data that `matches`.
    ///
    /// # Panics
    ///
    /// When it did not, or when the renderer is not a fake.
    pub fn assert_rendered(&self, template: &str, matches: impl Fn(&Json) -> bool) {
        let Mode::Fake(rendered) = &self.0 else {
            panic!("Typst is not faked");
        };
        let rendered = rendered.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(
            rendered
                .iter()
                .any(|(name, data)| name == template && matches(data)),
            "`{template}` was not rendered with matching data, only {rendered:?}",
        );
    }

    async fn render(
        &self,
        template: &str,
        data: &impl Serialize,
        format: Format,
    ) -> laravel::Result<Vec<u8>> {
        let data = serde_json::to_value(data)?;
        let engine = match &self.0 {
            Mode::Live(engine) => Arc::clone(engine),
            Mode::Fake(rendered) => {
                rendered
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push((template.to_owned(), data));
                return Ok(Vec::new());
            }
        };
        let main = format!("{}.typ", template.replace('.', "/"));
        let now = laravel::now();
        let mut encoded = Vec::new();
        ciborium::into_writer(&cbor(data), &mut encoded)
            .map_err(|e| laravel::Error::msg(e.to_string()))?;

        laravel::task::spawn_blocking(move || engine.render(&main, encoded, &now, format)).await?
    }
}

impl fmt::Debug for Typst {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Typst").finish_non_exhaustive()
    }
}

/// Laravel turns on `serde_json`'s `arbitrary_precision`, under which only `serde_json` itself
/// reads a JSON number as a number: Typst's `json()`, and CBOR written straight from the data, see
/// a map.
fn cbor(json: Json) -> Cbor {
    match json {
        Json::Null => Cbor::Null,
        Json::Bool(flag) => Cbor::Bool(flag),
        Json::Number(number) => number
            .as_i64()
            .map(Cbor::from)
            .or_else(|| number.as_f64().map(Cbor::from))
            .unwrap_or_else(|| Cbor::Text(number.to_string())),
        Json::String(text) => Cbor::Text(text),
        Json::Array(items) => Cbor::Array(items.into_iter().map(cbor).collect()),
        Json::Object(fields) => Cbor::Map(
            fields
                .into_iter()
                .map(|(key, value)| (Cbor::Text(key), cbor(value)))
                .collect(),
        ),
    }
}

/// What a template is rendered to.
#[derive(Clone, Copy)]
enum Format {
    Archival,
    Png,
}

/// What every render shares: the standard library and the fonts, both costly to build.
struct Engine {
    root: FsRoot,
    library: LazyHash<Library>,
    fonts: FontStore,
}

impl Engine {
    fn new(root: PathBuf) -> Self {
        let mut fonts = FontStore::new();
        fonts.extend(embedded());
        fonts.extend(scan(&root));
        Self {
            root: FsRoot::new(root),
            library: LazyHash::new(Library::default()),
            fonts,
        }
    }

    fn render(
        &self,
        main: &str,
        data: Vec<u8>,
        now: &ZonedDateTime,
        format: Format,
    ) -> laravel::Result<Vec<u8>> {
        let path = VirtualPath::new(main)
            .map_err(|error| laravel::Error::msg(format!("{main}: {error}")))?;
        let world = Page {
            engine: self,
            files: FileStore::new(Files {
                root: &self.root,
                data: Bytes::new(data),
            }),
            main: FileId::new(RootedPath::new(VirtualRoot::Project, path)),
            now,
        };

        let compiled = typst::compile::<PagedDocument>(&world);
        for warning in &compiled.warnings {
            tracing::warn!("{}", world.describe(warning));
        }
        let rendered = compiled
            .output
            .map_err(|errors| world.report(&errors))
            .and_then(|document| world.export(&document, format));

        // Typst's global cache only shrinks on eviction, and an entry's age counts every render in
        // the process: 30 keeps the few templates of an application warm.
        typst::comemo::evict(30);

        rendered
    }
}

/// The template directory, with the render's data standing in for `data.cbor`.
struct Files<'a> {
    root: &'a FsRoot,
    data: Bytes,
}

impl FileLoader for Files<'_> {
    fn load(&self, id: FileId) -> FileResult<Bytes> {
        if let VirtualRoot::Package(_) = id.root() {
            return Err(FileError::Package(PackageError::Other(Some(
                "packages are not supported".into(),
            ))));
        }
        if id.vpath().file_name() == Some("data.cbor") {
            return Ok(self.data.clone());
        }
        self.root.load(id.vpath())
    }
}

/// One render. The library stays the same from render to render and the data arrives as a file,
/// because Typst keys its cache on the library: data passed through `sys.inputs` would change it
/// every time.
struct Page<'a> {
    engine: &'a Engine,
    files: FileStore<Files<'a>>,
    main: FileId,
    now: &'a ZonedDateTime,
}

impl Page<'_> {
    fn export(&self, document: &PagedDocument, format: Format) -> laravel::Result<Vec<u8>> {
        if let Format::Png = format {
            return typst_render::render(&document.pages()[0], &RenderOptions::default())
                .encode_png()
                .map_err(|e| laravel::Error::msg(e.to_string()));
        }
        let standards = PdfStandards::new(&[PdfStandard::A_3b])
            .map_err(|error| laravel::Error::msg(error.message().as_str()))?;
        let options = PdfOptions {
            standards,
            timestamp: self.timestamp(),
            ..PdfOptions::default()
        };
        typst_pdf::pdf(document, &options).map_err(|errors| self.report(&errors))
    }

    fn timestamp(&self) -> Option<Timestamp> {
        let now = self.now;
        let at = |part: i8| u8::try_from(part).ok();
        Datetime::from_ymd_hms(
            now.year().into(),
            at(now.month())?,
            at(now.day())?,
            at(now.hour())?,
            at(now.minute())?,
            at(now.second())?,
        )
        .map(Timestamp::new_utc)
    }

    fn report(&self, errors: &[SourceDiagnostic]) -> laravel::Error {
        let lines: Vec<_> = errors.iter().map(|error| self.describe(error)).collect();
        laravel::Error::msg(lines.join("\n"))
    }

    /// `file:line:column: message` and Typst's hints, without the location when the diagnostic
    /// has none.
    fn describe(&self, diagnostic: &SourceDiagnostic) -> String {
        let location = diagnostic.span.id().and_then(|id| {
            let start = self.range(diagnostic.span)?.start;
            let (line, column) = self.source(id).ok()?.lines().byte_to_line_column(start)?;
            Some(format!(
                "{}:{}:{}: ",
                id.vpath().get_without_slash(),
                line + 1,
                column + 1
            ))
        });
        let hints = diagnostic
            .hints
            .iter()
            .map(|hint| format!("\n  hint: {}", hint.v));
        format!(
            "{}{}{}",
            location.unwrap_or_default(),
            diagnostic.message,
            hints.collect::<String>()
        )
    }
}

impl World for Page<'_> {
    fn library(&self) -> &LazyHash<Library> {
        &self.engine.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        self.engine.fonts.book()
    }

    fn main(&self) -> FileId {
        self.main
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        self.files.source(id)
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.files.file(id)
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.engine.fonts.font(index)
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        let offset =
            SignedDuration::try_from_secs_f64(offset.map_or(0.0, |offset| offset.seconds()))
                .ok()?;
        let now = self.now.checked_add(offset).ok()?;
        Datetime::from_ymd(
            now.year().into(),
            now.month().try_into().ok()?,
            now.day().try_into().ok()?,
        )
    }
}
