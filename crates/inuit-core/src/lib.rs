//! The core of Inuit: the plain description of a screen, without a standard
//! library.
//!
//! [`tree`] holds the description, [`lower`] reads it from View IR version 7,
//! [`json`] reads JSON, [`edit`] changes the text of a field and [`scratch`] is
//! the memory all of it needs. Nothing here calls a global allocator or needs an
//! operating system.

#![cfg_attr(not(test), no_std)]
#![deny(unsafe_code)]
#![warn(clippy::indexing_slicing, clippy::unwrap_used)]

pub mod color;
pub mod edit;
pub mod json;
pub mod lower;
pub mod math;
pub mod scratch;
pub mod theme;
mod through;
pub mod tree;

pub use lower::read_view_ir;
pub use tree::{Caret, Kind, Node, ReadError, Role, Screen, Selection, Warning};
