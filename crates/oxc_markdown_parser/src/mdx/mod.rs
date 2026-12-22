//! What only MDX has: JavaScript, JSX and how nodes are made of them (their types are in [`crate::ast`]).
//!
//! - `js`: the JavaScript lexer that finds where an expression or an ESM block ends
//! - `jsx`: the grammar of tags, which is MDX's own
//! - `directive`: the `{…}` that must not be read as an expression, a text or leaf directive's attributes
//! - `run`: tags and expressions alone on their lines
//! - `nodes`: from what was scanned to AST nodes, elements included
//!
//! Both phases call this, from an `mdx.rs` each (`block/engine/`, `inline/`), and it calls neither:
//! whatever needs the engine's or the tokenizer's state is there.

pub mod directive;
pub mod js;
pub mod jsx;
mod nodes;
mod run;

pub use nodes::{Item, Siblings};
pub use run::{Run, RunStep};
