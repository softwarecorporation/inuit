//! A screen drawn through the code of Inauguration and through the Rust gives
//! the same records and the same pixels.
//!
//! When the build links the files of `inaug/`, Inuit draws through them: on a
//! processor with numbers of 32 bits the helpers of the layout, the class names
//! and the placing of a picture call them, and in a guest the painter does too.
//! The feature `rust-way` of `inuit-inaug` lets this test ask for another way
//! although the libraries are linked. Every screen under `examples/` is drawn
//! through the Rust and twice through Inauguration with the software path: once
//! as a guest draws it, with the edge of a rounded rectangle in whole numbers,
//! and once with that edge in numbers of 32 bits where `inaug/scene/edge.in` is
//! linked. On a Mac with a graphics device that has Metal the first two ways
//! are drawn through Metal too. The records and every pixel must be the same,
//! and on macOS the wave must match the Apple Color Emoji fixture. Without the
//! libraries the test prints one line and passes.

use std::path::{Path, PathBuf};

/// A renderer of Metal, where the target has Metal.
#[cfg(any(target_os = "macos", target_os = "ios"))]
type Metal = inuit_gpu::metal::Renderer;
/// Nothing to draw with on a target that has no Metal.
#[cfg(not(any(target_os = "macos", target_os = "ios")))]
type Metal = ();

/// Every `.inui` file under `folder`, in order, each with the first file of
/// context that lies beside it, or with an empty context.
fn screens(folder: &Path, found: &mut Vec<(PathBuf, Vec<u8>)>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let entries: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    for path in &entries {
        if path.is_dir() {
            screens(path, found);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "inui")
        {
            // The context of a screen is `context.json` when its folder has one, and otherwise the first file of JSON beside it.
            let context = entries
                .iter()
                .filter(|other| other.parent() == path.parent())
                .find(|other| other.file_name().map(|name| name == "context.json").unwrap_or(false))
                .or_else(|| {
                    entries.iter().filter(|other| other.parent() == path.parent()).find(|other| other.extension().is_some_and(|extension| extension == "json"))
                })
                .and_then(|other| std::fs::read(other).ok())
                .unwrap_or_else(|| b"{}".to_vec());
            found.push((path.clone(), context));
        }
    }
}

/// One drawing of a screen: its records as words, its pixels with the software
/// path and, where Metal draws it, its pixels with Metal. A record is compared
/// as words because it holds colours as bits, and two copies of a NaN compare
/// as different although every bit is the same.
struct Drawing {
    records: Vec<[u32; 16]>,
    pixels: Vec<u8>,
    metal: Option<Vec<u8>>,
}

/// A record as sixteen words of 32 bits, which is how the guest reads it.
fn words(record: &inuit_scene::DrawRecord) -> [u32; 16] {
    [
        record.op,
        record.color,
        record.rect[0].to_bits(),
        record.rect[1].to_bits(),
        record.rect[2].to_bits(),
        record.rect[3].to_bits(),
        record.clip[0].to_bits(),
        record.clip[1].to_bits(),
        record.clip[2].to_bits(),
        record.clip[3].to_bits(),
        record.detail[0].to_bits(),
        record.detail[1].to_bits(),
        record.detail[2].to_bits(),
        record.detail[3].to_bits(),
        record.extra,
        record.border.to_bits(),
    ]
}

/// Draws a screen at the size of a phone, with one pixel for a point, in the
/// `way` that is asked for. Where `metal` is `None` the screen is not drawn
/// through Metal.
fn draw(
    host: &mut inuit::Host,
    metal: Option<&Metal>,
    screen: &Path,
    context: &[u8],
    size: (u32, u32),
    way: inuit_inaug::Way,
) -> Result<Drawing, String> {
    inuit_inaug::choose(way);
    host.set_folder(screen.parent().unwrap());
    let text = std::fs::read_to_string(screen).map_err(|error| error.to_string())?;
    let ir = inuit_crepus::lower_for_inuit(&text).map_err(|error| format!("{error:?}"))?;
    let frame = host
        .frame(ir.as_bytes(), context, size.0 as f32, size.1 as f32, 1.0)
        .map_err(|error| format!("{error:?}"))?;
    let source = inuit_gpu::Source {
        records: frame.records,
        masks: &frame.pages,
        pictures: &frame.images,
        marks: &frame.marks,
    };
    Ok(Drawing {
        records: frame.records.iter().map(words).collect(),
        pixels: inuit::software(&frame),
        metal: metal.map(|renderer| {
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            {
                renderer
                    .render(&source, size.0, size.1)
                    .expect("Metal draws the frame")
                    .pixels
            }
            #[cfg(not(any(target_os = "macos", target_os = "ios")))]
            {
                let _ = (renderer, &source, size);
                Vec::new()
            }
        }),
    })
}

#[test]
fn screens_drawn_through_inauguration_and_through_rust_are_the_same() {
    if inuit_inaug::paint().is_none() {
        println!(
            "inauguration: the code of Inauguration is not linked into this test, so no screen was drawn both ways. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off."
        );
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let font = std::fs::read(root.join("examples/fonts/Geist-Regular.ttf"))
        .expect("the font of the tests");
    let mut host = inuit::Host::new(font, 0).expect("the font is read");
    for (data, index) in inuit::system_fallbacks() {
        host.add_fallback(data, index)
            .expect("a fallback font is read");
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let metal = inuit_gpu::metal::Renderer::new();
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let metal = match &metal {
        Ok(renderer) => Some(renderer),
        Err(error) => {
            eprintln!("Skipping Metal: {error}");
            None
        }
    };
    // A target without Metal compares the software path alone.
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    let metal: Option<&Metal> = None;
    let mut found = Vec::new();
    screens(&root.join("examples"), &mut found);
    assert!(
        found.len() >= 10,
        "the screens of the examples: {}",
        found.len()
    );

    // The ways through Inauguration: as a guest draws, and with the edge of a
    // rounded rectangle in numbers of 32 bits where that library is linked.
    let numbers = inuit_inaug::edge().is_some();
    // Noisy rows fill the output during FINISH or partway through a band.
    for (width, height, noisy) in [
        (1, 1, false), (17, 3, false), (257, 129, false),
        (30_000, 1, true), (257, 257, true),
    ] {
        let stride = width * 4;
        let row: Vec<_> = (0..stride).map(|i| i as u8).collect();
        let mut pixels = row.repeat(height as usize);
        pixels[(stride * height - 2) as usize] ^= 0xff;
        if noisy {
            let mut value = 42u32;
            for pixel in pixels.chunks_exact_mut(4) {
                value = value.wrapping_mul(1664525).wrapping_add(1013904223);
                pixel.copy_from_slice(&value.to_be_bytes());
            }
        }
        inuit_inaug::choose(inuit_inaug::Way::Rust);
        let expected = inuit::png_bytes(width, height, &pixels);
        inuit_inaug::choose(inuit_inaug::Way::Inauguration);
        let encoded = inuit_inaug::encode_png(width, height, &pixels);
        if cfg!(any(target_os = "macos", all(target_os = "linux", target_env = "gnu")))
            && std::env::var("INUIT_INAUGURATION").as_deref() == Ok("required")
        {
            assert!(encoded.is_some(), "missing native PNG encoder");
        }
        if let Some(png) = encoded {
            assert!(png == expected, "PNG differs at {width}×{height}");
        }
    }
    let ways = [
        (inuit_inaug::Way::Inauguration, true),
        (inuit_inaug::Way::Numbers, numbers),
    ];
    let (mut drawn, mut refused, mut records, mut through_metal, mut in_numbers) = (0, 0, 0, 0, 0);
    for (screen, context) in &found {
        let size = if screen.ends_with("emoji/Wave.inui") {
            (120, 68)
        } else {
            (390, 844)
        };
        let rust = draw(&mut host, metal, screen, context, size, inuit_inaug::Way::Rust);
        for (way, linked) in ways {
            if !linked {
                continue;
            }
            // The pixels of Metal do not depend on the way the painter takes.
            let metal = if way == inuit_inaug::Way::Numbers { None } else { metal };
            let through = draw(&mut host, metal, screen, context, size, way);
            let (through, rust) = match (through, &rust) {
                (Ok(through), Ok(rust)) => (through, rust),
                (Err(through), Err(reason)) => {
                    assert_eq!(
                        through,
                        reason.as_str(),
                        "{}: the two ways refuse the screen for different reasons",
                        screen.display()
                    );
                    eprintln!("{}: refused by both ways: {through}", screen.display());
                    refused += 1;
                    continue;
                }
                (through, rust) => panic!(
                    "{}: drawn through Inauguration: {:?}, drawn through the Rust: {:?}",
                    screen.display(),
                    through.err(),
                    rust.as_ref().err()
                ),
            };
            assert_eq!(
                through.records,
                rust.records,
                "{}: the records differ between the two ways",
                screen.display()
            );
            assert_eq!(
                through.pixels,
                rust.pixels,
                "{}: the pixels of the software path differ between the two ways",
                screen.display()
            );
            if way == inuit_inaug::Way::Numbers {
                in_numbers += 1;
                continue;
            }
            assert_eq!(through.metal.is_some(), rust.metal.is_some());
            if let (Some(through), Some(rust)) = (&through.metal, &rust.metal) {
                assert_eq!(
                    through,
                    rust,
                    "{}: the pixels of Metal differ between the two ways",
                    screen.display()
                );
                through_metal += 1;
            }
            // The reference uses Apple Color Emoji. All hosts compare both renderers above.
            #[cfg(target_os = "macos")]
            if screen.ends_with("emoji/Wave.inui") {
                let expected = include_bytes!("../../../examples/emoji/Wave.png");
                assert!(
                    inuit::png_bytes(120, 68, &rust.pixels) == expected,
                    "the wave drawn through the Rust is not the picture beside it"
                );
            }
            drawn += 1;
            records += through.records.len();
        }
    }
    inuit_inaug::choose(inuit_inaug::Way::Built);
    let with_metal = if through_metal > 0 {
        format!(", and every pixel of Metal for {through_metal} of them")
    } else {
        String::new()
    };
    let in_numbers = if in_numbers > 0 {
        format!(" The {in_numbers} screens were also drawn with the edge of a rounded rectangle in numbers of 32 bits, and gave the same records and pixels.")
    } else {
        String::new()
    };
    println!(
        "{drawn} screens drawn through Inauguration and through the Rust: {records} records are the same, and so is every pixel of the software path{with_metal}; {refused} screens are refused the same way by both ways.{in_numbers}"
    );
    assert!(drawn > 0, "no screen was drawn");
}
