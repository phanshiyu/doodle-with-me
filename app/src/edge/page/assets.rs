//! The built board page, inside the program.

/// Changes with the page, so that the program is built again with it.
const _: &str = env!("DOODLE_PAGE");

#[cfg(page_built)]
static PAGE: include_dir::Dir<'_> = include_dir::include_dir!("$CARGO_MANIFEST_DIR/../board/dist");

pub(super) const BUILT: bool = cfg!(page_built);

pub(super) fn file(path: &str) -> Option<&'static [u8]> {
    #[cfg(page_built)]
    {
        PAGE.get_file(path).map(include_dir::File::contents)
    }
    #[cfg(not(page_built))]
    {
        let _ = path;
        None
    }
}

pub(super) fn kind(path: &str) -> &'static str {
    match path.rsplit_once('.').map(|(_, ending)| ending) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("woff2") => "font/woff2",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        _ => "application/octet-stream",
    }
}
