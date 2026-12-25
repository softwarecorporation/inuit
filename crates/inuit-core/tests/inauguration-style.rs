//! Compares the class names that name a leading, a border and a radius, as the
//! Rust reads them and as Inauguration reads them.
//!
//! `inaug/layout/style.in` holds `leading`, `border_width`, `border` and `rounding` of
//! `inuit_core::lower` written in Inauguration, on the reader of decimals of
//! `inaug/layout/decimal.in`, which that file imports. When the library is built, it is
//! linked here and each function is called through C on the same classes as the
//! Rust, over the cases of `common/style_names.rs`: every string of up to three
//! characters over the letters, digits and signs that the names use, alone and
//! after `leading-`, `border-` and `rounded-`; every side and corner with every
//! size of the two scales; decimals in square brackets and plain; and longer
//! names drawn from a fixed seed. Whether a class is read, and every word the
//! readers write, must be the same. Without the library the test prints one
//! line and passes.

#[path = "common/style_names.rs"]
mod style_names;


/// What the words lent to the readers hold before the call.
const MARK: usize = 0xa5a5_a5a5_a5a5_a5a5;

#[test]
fn group_effects_require_exact_edges_and_pixel_units() {
    for (i, name) in ["top-left", "top", "top-right", "left", "center", "right", "bottom-left", "bottom", "bottom-right"].iter().enumerate() {
        let pivot = [(i % 3) as f32 / 2., (i / 3) as f32 / 2.];
        assert_eq!(inuit_inaug::group_origin(&format!("origin-{name}")), Some(pivot));
    }
    for name in ["top-", "top-center", "left-top", "bottomright", "bottom-左", "center\0"] {
        assert_eq!(inuit_inaug::group_origin(&format!("origin-{name}")), None);
    }
    for (name, radius) in [("-none", 0.), ("-sm", 4.), ("", 8.), ("-md", 12.), ("-lg", 16.),
        ("-xl", 24.), ("-2xl", 40.), ("-3xl", 64.), ("-[1.25e1px]", 12.5)] {
        assert_eq!(inuit_inaug::group_blur(&format!("blur{name}")), Some(radius));
    }
    for name in ["blur-", "blur-full", "blur-[1]", "blur-[-1px]", "blur-[infpx]", "blur-[1rem]"] {
        assert_eq!(inuit_inaug::group_blur(name), None);
    }
}

#[test]
fn line_limits_accept_only_positive_signed_32_bit_counts() {
    assert_eq!(inuit_inaug::line_limit_of("truncate"), Some(0));
    assert_eq!(inuit_inaug::line_limit_of("truncate-1"), None);
    for suffix in ["", "+", "-1", "0", "+0", "1", "+0000000000000012", "2147483647",
        "2147483648", "4294967297", "9999999999999999999999", "1.0", " 2", "2\0", "１２"] {
        let expected = suffix.parse::<i32>().ok().filter(|n| *n > 0).map(|n| n as u32);
        assert_eq!(inuit_inaug::line_limit_of(&format!("line-clamp-{suffix}")), expected, "{suffix:?}");
    }
}

#[test]
fn class_names_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::style() else {
        println!("inauguration: the library of inaug/layout/style.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off.");
        return;
    };

    let mut work = [MARK; 64];
    let (mut cases, mut read) = (0, 0);
    style_names::for_each(1, |case| {
        let expected = style_names::answer(case);
        let reader = match case.function {
            style_names::LEADING => inaug.leading,
            style_names::BORDER_WIDTH => inaug.border_width,
            style_names::BORDER => inaug.border,
            _ => inaug.rounding,
        };
        let mut out = [MARK; 2];
        work.fill(MARK);
        // SAFETY: the readers are lent the class and 40 words that hold nothing else.
        let given = unsafe { reader(case.class.as_ptr(), case.class.len(), out.as_mut_ptr(), work.as_mut_ptr(), 40) };
        assert_eq!(given, isize::from(expected.code), "{case:?}");
        // A width is one word. The other readers write a second one too.
        let words = if case.function == style_names::BORDER_WIDTH { 1 } else { 2 };
        let written: Vec<usize> = [expected.first, expected.second].iter().take(words).map(|word| *word as usize).collect();
        if expected.code == 1 {
            assert_eq!(out[..words], written[..], "the words written: {case:?}");
            assert!(out[words..].iter().all(|word| *word == MARK), "the words lent and not written: {case:?}");
            read += 1;
        } else {
            assert_eq!(out, [MARK; 2], "the words lent, which nothing was written to: {case:?}");
        }
        assert!(work[40..].iter().all(|word| *word == MARK), "the words beyond the room lent: {case:?}");
        cases += 1;
    });
    println!(
        "{cases} calls of the readers of a leading, a border and a radius compared: whether a class is read and every word written are the same as the Rust gives, and {read} classes are read."
    );
}
