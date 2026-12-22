//! The tests of the build script of this crate. Cargo compiles no build script
//! as a test, so this file includes it as a module and runs the tests in it.

#[allow(dead_code)]
#[path = "../build.rs"]
mod script;
