use crate::{Drawn, http::Surface};
use surface_view::reader::Reader;

/// One message, complete in itself: no script, no other file, and every address whole.
pub struct Letter {
    pub html: String,
    pub text: Option<String>,
}
impl Surface {
    /// Draws a view marked `letter`. `site` is where its addresses lead, such as `https://example.com`.
    pub fn letter<T: Drawn>(&self, title: &str, model: &T, reader: &Reader, site: &str) -> Letter {
        let (body, css) = self.lettered(model, reader);
        let whole = |s: &str| s.replace(" href=\"/", &format!(" href=\"{site}/")).replace(" src=\"/", &format!(" src=\"{site}/"));
        let title = crate::http::escape(title);
        Letter {
            html: format!(
                "<!doctype html><html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><meta name=\"color-scheme\" content=\"light\"><title>{title}</title><style>{css}</style></head><body>{}</body></html>",
                crate::http::escape(&reader.language),
                whole(&body)
            ),
            text: self.has_text(T::VIEW).then(|| self.text(T::VIEW, model, reader)),
        }
    }
}
