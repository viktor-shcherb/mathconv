//! Tokenising XML and HTML markup, shared by the readers of formats
//! written in it: the scanner that splits the input into text and tags,
//! and the decoding of entities and character references.
//!
//! Neither part knows the elements of a format. A reader decides what a
//! tag means, which attributes it keeps and how the elements nest.

mod references;
mod scan;

pub use references::{decode, unknown_references};
pub use scan::{Attribute, Markup, Scanner, Tag};
