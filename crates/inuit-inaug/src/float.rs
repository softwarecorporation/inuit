//! The binding of `inaug/float.in`, the arithmetic of a number of JSON in
//! software. Every function takes and returns the bits of a number of 64 bits as
//! one integer. Each rounds to the nearest value and, halfway between two, to
//! the one whose last bit is 0.

type Bits = u64;

/// The functions of `inaug/float.in`, each with the C calling convention.
pub struct Float {
    /// The bits of the number nearest to a whole number, as `as` makes a float
    /// of 64 bits of it in the Rust.
    pub from_word: unsafe extern "C" fn(word: Bits) -> Bits,
    /// The bits of ten times the number.
    pub times_ten: unsafe extern "C" fn(bits: Bits) -> Bits,
    /// The bits of a tenth of the number.
    pub over_ten: unsafe extern "C" fn(bits: Bits) -> Bits,
    /// 1 when the number is finite, and 0 when it is too large for its exponent
    /// or is not a number.
    pub lives: unsafe extern "C" fn(bits: Bits) -> Bits,
    // Internal branches have no relocations. Keep every helper in place even
    // though Rust never calls it directly.
    called: [unsafe extern "C" fn(); 2],
}

impl Float {
    /// How many functions of `inaug/float.in` this binding names, which keeps
    /// them all for the linker.
    pub fn kept(&self) -> usize {
        4 + self.called.len()
    }
}

/// The functions of `inaug/float.in`, or `None` without the library.
#[cfg(inauguration_float)]
pub fn float() -> Option<&'static Float> {
    unsafe extern "C" {
        #[link_name = "inuit-float-from-word"]
        fn from_word(word: Bits) -> Bits;
        #[link_name = "inuit-float-times-ten"]
        fn times_ten(bits: Bits) -> Bits;
        #[link_name = "inuit-float-over-ten"]
        fn over_ten(bits: Bits) -> Bits;
        #[link_name = "inuit-float-lives"]
        fn lives(bits: Bits) -> Bits;
        #[link_name = "float-keep"]
        fn keep();
        #[link_name = "float-top"]
        fn top();
    }
    static FLOAT: Float = Float {
        from_word,
        times_ten,
        over_ten,
        lives,
        called: [keep, top],
    };
    crate::given(&FLOAT)
}

#[cfg(not(inauguration_float))]
pub fn float() -> Option<&'static Float> {
    None
}
