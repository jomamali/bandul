//! In-process Typst rendering for wasm: compiles one math snippet to SVG using
//! the fonts bundled in `typst-assets`.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime};
use typst::Library;
use typst::layout::PagedDocument;
use typst::syntax::{FileId, Source, VirtualPath};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::World;

struct TypstWorld {
    library: &'static LazyHash<Library>,
    book: &'static LazyHash<FontBook>,
    fonts: &'static [Font],
    main: FileId,
    source: Source,
}

impl TypstWorld {
    fn new(math_src: &str) -> Self {
        let main = FileId::new_fake(VirtualPath::new("/main.typ"));
        let markup = format!(
            "#set page(width: auto, height: auto, margin: 4pt, fill: none)\n\
             #set text(font: \"New Computer Modern\", size: 24pt, fill: rgb(\"#e6e8eb\"))\n\
             $ {math_src} $\n"
        );
        Self {
            library: library(),
            book: book(),
            fonts: fonts(),
            main,
            source: Source::new(main, markup),
        }
    }
}

impl World for TypstWorld {
    fn library(&self) -> &LazyHash<Library> {
        self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        self.book
    }

    fn main(&self) -> FileId {
        self.main
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main {
            Ok(self.source.clone())
        } else {
            Err(FileError::NotFound(id.vpath().as_rooted_path().into()))
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        Err(FileError::NotFound(id.vpath().as_rooted_path().into()))
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }

    fn today(&self, _offset: Option<i64>) -> Option<Datetime> {
        None
    }
}

fn fonts() -> &'static [Font] {
    static FONTS: OnceLock<Vec<Font>> = OnceLock::new();
    FONTS.get_or_init(|| {
        typst_assets::fonts()
            .flat_map(|data| Font::iter(Bytes::new(data)))
            .collect()
    })
}

fn book() -> &'static LazyHash<FontBook> {
    static BOOK: OnceLock<LazyHash<FontBook>> = OnceLock::new();
    BOOK.get_or_init(|| LazyHash::new(FontBook::from_fonts(fonts())))
}

fn library() -> &'static LazyHash<Library> {
    static LIBRARY: OnceLock<LazyHash<Library>> = OnceLock::new();
    LIBRARY.get_or_init(|| LazyHash::new(Library::builder().build()))
}

/// Compile a Typst math expression into a borderless, transparent SVG.
pub fn render_math(math_src: &str) -> String {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(svg) = guard.get(math_src) {
            return svg.clone();
        }
    }

    let world = TypstWorld::new(math_src);
    let svg = typst::compile::<PagedDocument>(&world)
        .output
        .ok()
        .and_then(|document| document.pages.first().map(typst_svg::svg))
        .unwrap_or_default();

    if let Ok(mut guard) = cache.lock() {
        guard.insert(math_src.to_string(), svg.clone());
    }
    svg
}
