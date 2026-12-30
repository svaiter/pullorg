//! A pull parser for [Org-mode], in the style of [pulldown-cmark].
//!
//! ```
//! use pullorg::{html, Parser};
//!
//! let source = "* A headline\nSome /italic/ text.";
//! let parser = Parser::for_export(source);
//! let mut out = String::new();
//! html::push_html(&mut out, parser);
//! ```
//!
//! The parser produces a flat stream of [`Event`]s. Containers are delimited
//! by [`Event::Start`] and [`Event::End`]; see [`Tag`] for the list of
//! containers. The vocabulary follows the [Org syntax] document and the
//! behaviour follows `org-element.el`, the reference implementation shipped
//! with Emacs.
//!
//! [Org-mode]: https://orgmode.org
//! [pulldown-cmark]: https://docs.rs/pulldown-cmark
//! [Org syntax]: https://orgmode.org/worg/org-syntax.html

#![warn(missing_docs)]
#![forbid(unsafe_code)]

use std::borrow::Cow;

mod element;
mod entities;
mod event;
pub mod html;
mod object;
mod options;
mod parser;
mod strings;

pub use event::*;
pub use options::{Options, SubSuperscripts};
pub use parser::{OffsetIter, Parser};
pub use strings::CowStr;

/// Replace CRLF line endings with LF before parsing, leaving lone CRs alone.
///
/// Returns a borrowed string when there are no CRLF pairs. If you use
/// [`Parser::into_offset_iter`], index the returned text with the ranges,
/// not the original input.
///
/// ```
/// use pullorg::{normalize_line_endings, Parser};
///
/// let source = normalize_line_endings("* Title\r\nBody\r\n");
/// assert_eq!(source, "* Title\nBody\n");
/// let parser = Parser::new(&source);
/// ```
pub fn normalize_line_endings(source: &str) -> Cow<'_, str> {
    if source.contains("\r\n") {
        Cow::Owned(source.replace("\r\n", "\n"))
    } else {
        Cow::Borrowed(source)
    }
}
