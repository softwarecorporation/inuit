//! Prints the View IR that an `.inui` file lowers to, with the files of its
//! includes and of its components found beside it.
//!
//! ```text
//! cargo run -p inuit-crepus --example lower -- examples/includes/sections/garden.crepus
//! ```
//!
//! The JSON is what `inuit render` draws, so a screen with components can be
//! drawn headlessly:
//!
//! ```text
//! cargo run -p inuit-crepus --example lower -- examples/includes/sections/garden.crepus > screen.json
//! cargo run -p inuit -- render screen.json --context examples/includes/context.json --snap garden.png
//! ```

fn main() {
    let Some(file) = std::env::args().nth(1) else {
        eprintln!("usage: lower <file.inui>");
        std::process::exit(2);
    };
    match inuit_crepus::lower_for_inuit_at(std::path::Path::new(&file)) {
        Ok(ir) => println!("{ir}"),
        Err(error) => {
            eprintln!("lower: {file}: {error}");
            std::process::exit(1);
        }
    }
}
