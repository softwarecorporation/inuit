//! The code of Inuit that is written in Inauguration, bound so that Rust can
//! call it.
//!
//! Each file `inaug/<name>.in` is one piece, which `scripts/inaugurate.sh`
//! compiles into a static library. The binding of a library is `src/<name>.rs`,
//! with `_` for every `-` in its name. The build script of this crate links a
//! library into what uses the crate when it exists for the machine and is
//! newer than its source, and it lists the bindings of `src/`, so a new piece
//! needs no change to any other file. A binding gives the functions of its
//! library when it is linked and `None` when it is not, so a test can say so
//! and pass on every machine.
//!
//! Every argument and every result of these functions is an integer of 64
//! bits, and each function writes only into memory the caller lends, as its
//! file of Inauguration says.
//!
//! A binding must name every function of its library. A call from one function
//! of the library to another is a branch to a fixed distance, which nothing
//! lets the linker repair. Rust has the linker remove the code that nothing
//! uses, and a function that nothing names disappears, so the calls around it
//! end in other code. The binding of the editing does it with a private field
//! that holds the functions only its own library calls, and [`Edit::kept`]
//! counts them.

#![no_std]

// The build script writes the list of the bindings: for each file of `src/`
// besides this one, a module that names its file and a re-export of everything
// it gives.
include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
