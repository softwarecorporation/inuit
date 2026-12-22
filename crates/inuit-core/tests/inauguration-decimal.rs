//! Compares the reader of a decimal number as the Rust does it and as
//! Inauguration does it.
//!
//! `inaug/decimal.in` reads a decimal and gives the 32 bits of the nearest
//! number, as `parse::<f32>()` does in the Rust. Five class names of a style in
//! `inuit-core` read a decimal this way. When the library is built, it is linked
//! here and is called through C on the same text as the Rust, over the cases of
//! `common/decimals.rs`: every short string over an alphabet of the parts of a
//! number, numbers with every kind of point and exponent, exact midpoints
//! between two numbers of 32 bits and their neighbours, whole numbers near
//! powers of two, long strings of digits, and numbers printed by Rust. The
//! bits the port gives must be the bits the Rust gives, and where the Rust
//! refuses the text the port must refuse it too. Without the library the test
//! prints one line and passes.

#[path = "common/decimals.rs"]
mod decimals;


/// What the words lent to the reader hold before the call.
const MARK: usize = 0x5a5a_5a5a_5a5a_5a5a;

#[test]
fn decimals_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::decimal() else {
        println!("inauguration: the library of inaug/decimal.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off.");
        return;
    };
    // `inaug/style.in` imports `inaug/decimal.in`, so this test links the
    // library that holds the class names and the arithmetic in software too.
    // Every function of it is named, as `keep_whole_numbers` says.
    assert_eq!(inuit_inaug::keep_whole_numbers(), 65, "the bindings must name every function the library holds");

    let mut work = [MARK; 64];
    let (mut read, mut refused) = (0, 0);
    let cases = decimals::for_each(1, |text| {
        let expected = match text.parse::<f32>() {
            Ok(value) => value.to_bits() as isize,
            Err(_) => -1,
        };
        // The words beyond the forty the reader needs must stay as they are.
        work.fill(MARK);
        // SAFETY: the reader is lent the text and 40 words that hold nothing else.
        let given = unsafe { (inaug.read)(text.as_ptr(), text.len(), work.as_mut_ptr(), 40) };
        assert_eq!(given, expected, "{text}");
        assert!(work[40..].iter().all(|word| *word == MARK), "the words beyond the room lent, after {text}");
        read += usize::from(expected != -1);
        refused += usize::from(expected == -1);
    });
    println!(
        "{cases} texts compared: the reader of Inauguration gives the 32 bits the Rust gives for {read} of them and refuses {refused} as the Rust does."
    );

    // A reader lent too few words says how many it needs and writes only what
    // it was lent.
    let long = format!("{}e-165", "12345678901234567890".repeat(10));
    let expected = long.parse::<f32>().unwrap().to_bits() as isize;
    let mut too_small = 0;
    for room in 0..=40usize {
        work.fill(MARK);
        // SAFETY: the reader is lent the text and `room` words of the buffer.
        let given = unsafe { (inaug.read)(long.as_ptr(), long.len(), work.as_mut_ptr(), room) };
        assert!(
            given == expected || given == -42,
            "with {room} words the reader gave {given} for a number whose bits are {expected}"
        );
        assert!(work[room..].iter().all(|word| *word == MARK), "the words beyond {room} words lent");
        too_small += usize::from(given == -42);
    }
    println!("Lent fewer words than it needs, the reader gives -2 less than the 40 it needs: {too_small} times between 0 and 39 words lent, and it writes nothing beyond the words it was lent.");
}
