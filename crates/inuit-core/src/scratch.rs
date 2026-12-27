//! A bump arena over memory the caller owns.
//!
//! Every part of the core that needs memory takes a `Scratch`. Nothing in the
//! core calls a global allocator, so a guest with no allocator can run it.
//! When the arena runs out, the call returns [`Full`], which says how many
//! bytes the arena needed at that moment. The caller can retry with a bigger
//! buffer.
//!
//! A temporary arena borrows the free bytes until its last use. Otherwise,
//! [`Scratch::reset_to`] frees everything allocated after a [`Scratch::mark`].
//! Nothing allocated after the mark may be used after that.
//!
//! Typed storage is initialized before it is exposed: [`Scratch::filled`],
//! [`Scratch::init_with`] and [`Scratch::put_slice`] write every value they
//! hand out, and [`Scratch::reserve`] lends slots that are not values yet. A
//! cache that keeps values from one call to the next reads them back with
//! [`Scratch::retain`], which asks the caller to hold that they are there.

// The arena is the one place in the core that turns a pointer into a slice.
#![allow(unsafe_code)]

use core::marker::PhantomData;
use core::mem::{self, MaybeUninit};

/// The arena is full.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Full {
/// The arena size, in bytes, that the failed call needed at that moment.
    pub needed: usize,
}

/// A place in the arena to return to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark(usize);

/// Memory the caller owns, handed out from the front.
///
/// The three pointers lie in a row in the order in which `inaug/data/scratch.in`
/// lends an arena: the base, the end and the next free byte. So a function of
/// Inauguration can take this arena as it is.
#[repr(C)]
pub struct Scratch<'a> {
    start: *mut u8,
    end: *mut u8,
    next: *mut u8,
    lifetime: PhantomData<&'a mut u8>,
}

impl<'a> Scratch<'a> {
    /// Wraps a buffer. Nothing is written to it until something is allocated.
    pub fn new(buf: &'a mut [u8]) -> Self {
        let range = buf.as_mut_ptr_range();
        Self { start: range.start, end: range.end, next: range.start, lifetime: PhantomData }
    }

    /// Bytes handed out so far, alignment gaps included.
    pub fn used(&self) -> usize {
        self.next as usize - self.start as usize
    }

    /// Bytes still free.
    pub fn remaining(&self) -> usize {
        self.end as usize - self.next as usize
    }

    /// Borrows the free space without advancing this arena. The returned
    /// arena and its allocations cannot outlive the exclusive borrow.
    /// Keep the original base so `Full::needed` includes the caller's prefix.
    pub fn temporary(&mut self) -> Scratch<'_> {
        Scratch { start: self.start, end: self.end, next: self.next, lifetime: PhantomData }
    }

    /// A place to return to later with [`Self::reset_to`].
    pub fn mark(&self) -> Mark {
        Mark(self.used())
    }

    /// The arena as the three words that `inaug/data/scratch.in` lends: the base,
    /// the end and the next free byte.
    fn arena(&mut self) -> *mut usize {
        // SAFETY: the three pointers are `usize`-sized, lie in a row in the order of the arena, and are aligned.
        core::ptr::addr_of_mut!(self.start).cast::<usize>()
    }

    /// Frees everything allocated after `mark`, through Inauguration when the
    /// build has linked `inaug/data/scratch.in` and in the Rust otherwise.
    ///
    /// # Safety
    ///
    /// Nothing allocated after `mark` may be used after this call.
    pub unsafe fn reset_to(&mut self, mark: Mark) {
        if let Some(inaug) = inuit_inaug::arena() {
            // SAFETY: the arena is this scratch, and the mark is a place in it.
            unsafe { (inaug.reset_to)(self.arena(), mark.0) };
            return;
        }
        if mark.0 <= self.used() {
            self.next = self.start.wrapping_add(mark.0);
        }
    }

    /// Hands out `len` bytes aligned to `align`, through Inauguration when the
    /// build has linked `inaug/data/scratch.in` and in the Rust otherwise.
    pub fn alloc(&mut self, len: usize, align: usize) -> Result<&'a mut [u8], Full> {
        if let Some(inaug) = inuit_inaug::arena() {
            let mut needed = 0usize;
            // SAFETY: the arena is this scratch, and `needed` is one writable word.
            let start = unsafe { (inaug.alloc)(self.arena(), len, align, &mut needed) };
            if start.is_null() {
                return Err(Full { needed });
            }
            // SAFETY: the arena lent `len` bytes at `start`, inside the buffer
            // and never handed out before, since `next` only moves forward
            // until a reset, which is the caller's side of the contract.
            return Ok(unsafe { core::slice::from_raw_parts_mut(start, len) });
        }
        if !align.is_power_of_two() {
            return Err(Full { needed: usize::MAX });
        }
        let skip = self.next.align_offset(align);
        if skip.saturating_add(len) > self.remaining() {
            return Err(Full { needed: self.used().saturating_add(skip).saturating_add(len) });
        }
        let start = self.next.wrapping_add(skip);
        self.next = start.wrapping_add(len);
        // SAFETY: `start..start + len` is inside the buffer and was never
        // handed out before, because `next` only moves forward until a reset,
        // which is the caller's side of the contract.
        Ok(unsafe { core::slice::from_raw_parts_mut(start, len) })
    }

    /// Hands out `len` values, and each is `value` at its own position before
    /// any of them can be read.
    pub fn init_with<T>(&mut self, len: usize, mut value: impl FnMut(usize) -> T) -> Result<&'a mut [T], Full> {
        let slots = self.reserve::<T>(len)?;
        for (at, slot) in slots.iter_mut().enumerate() {
            slot.write(value(at));
        }
        // SAFETY: every slot was written above.
        Ok(unsafe { slots.assume_init_mut() })
    }

    /// Lends `len` values of `T` that the arena already holds.
    ///
    /// # Safety
    ///
    /// Every slot lent must already hold a value of `T`. This is for memory a
    /// cache keeps from one call to the next and reads back at the next.
    /// Storage that is new must be written through [`Self::reserve`],
    /// [`Self::filled`], [`Self::init_with`] or [`Self::put_slice`] before it
    /// is read as values of `T`.
    pub unsafe fn retain<T>(&mut self, len: usize) -> Result<&'a mut [T], Full> {
        let slots = self.reserve::<T>(len)?;
        // SAFETY: the caller holds that every slot already holds a value of `T`.
        Ok(unsafe { slots.assume_init_mut() })
    }

    /// Reserves slots without treating the caller's bytes as values of `T`.
    pub fn reserve<T>(&mut self, len: usize) -> Result<&'a mut [MaybeUninit<T>], Full> {
        let bytes = len
            .checked_mul(mem::size_of::<T>())
            .ok_or(Full { needed: usize::MAX })?;
        let out = self.alloc(bytes, mem::align_of::<T>())?;
        // SAFETY: MaybeUninit has T's size and alignment and accepts any bytes.
        Ok(unsafe { core::slice::from_raw_parts_mut(out.as_mut_ptr().cast(), len) })
    }

    /// Initializes every slot with the same value.
    pub fn filled<T: Copy>(&mut self, len: usize, value: T) -> Result<&'a mut [T], Full> {
        let slots = self.reserve::<T>(len)?;
        slots.fill(MaybeUninit::new(value));
        // SAFETY: fill initialized every slot.
        Ok(unsafe { slots.assume_init_mut() })
    }

    /// Copies plain values into the arena.
    pub fn put_slice<T: Copy>(&mut self, values: &[T]) -> Result<&'a [T], Full> {
        Ok(self.put_slice_mut(values)?)
    }

    /// Copies plain values into the arena and hands them out as mutable.
    pub fn put_slice_mut<T: Copy>(&mut self, values: &[T]) -> Result<&'a mut [T], Full> {
        Ok(self.reserve(values.len())?.write_copy_of_slice(values))
    }

    /// Lends the arena to a function of Inauguration that writes a text into
    /// it. The function gets the arena and two words: it writes the address of
    /// the text to the first and its length in bytes to the second. Gives what
    /// the function returned and the two words.
    pub(crate) fn lend(&mut self, write: impl FnOnce(*mut usize, *mut usize) -> usize) -> (usize, [usize; 2]) {
        let mut words = [0usize; 2];
        let code = write(self.arena(), words.as_mut_ptr());
        (code, words)
    }

    /// The text that a function of Inauguration wrote, at the address and the
    /// length in `words`. The function lends it from its source or writes it
    /// into this arena as UTF-8, as its binding says.
    ///
    /// # Safety
    /// The words must describe valid UTF-8 that remains readable for `'a`.
    pub(crate) unsafe fn written(&self, words: [usize; 2]) -> &'a str {
        // SAFETY: the binding of the function says that it writes `words[1]`
        // bytes of UTF-8 at `words[0]`, in the source it was lent or in this
        // arena, both of which live as long as the arena.
        unsafe { core::str::from_utf8_unchecked(core::slice::from_raw_parts(words[0] as *const u8, words[1])) }
    }

    /// Copies a string into the arena.
    pub fn put_str(&mut self, text: &str) -> Result<&'a str, Full> {
        let bytes = self.put_slice(text.as_bytes())?;
        core::str::from_utf8(bytes).map_err(|_| Full { needed: self.used() })
    }
}

/// A list that grows in a [`Scratch`].
///
/// When it is full it takes a block twice the size and copies its values
/// across. The old block stays used, so a list wastes at most as much memory as
/// it uses.
#[derive(Debug)]
pub struct ScratchVec<'a, T: Copy> {
    items: &'a mut [MaybeUninit<T>],
    len: usize,
}

impl<'a, T: Copy> ScratchVec<'a, T> {
    /// A list with room for `capacity` values.
    pub fn with_capacity(scratch: &mut Scratch<'a>, capacity: usize) -> Result<Self, Full> {
        Ok(Self { items: scratch.reserve(capacity)?, len: 0 })
    }

    /// A list with room for four values.
    pub fn new(scratch: &mut Scratch<'a>) -> Result<Self, Full> {
        Self::with_capacity(scratch, 4)
    }

    /// Number of values in the list.
    pub const fn len(&self) -> usize {
        self.len
    }

    /// True when the list holds nothing.
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Discards the values, keeping the storage for the next set.
    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// The values in the list.
    pub fn as_slice(&self) -> &[T] {
        // SAFETY: push advances len only after writing the slot.
        unsafe { self.items[..self.len].assume_init_ref() }
    }

    /// The values in the list, to change in place.
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        // SAFETY: push advances len only after writing the slot.
        unsafe { self.items[..self.len].assume_init_mut() }
    }

    /// The values in the list. The list cannot be used afterwards.
    pub fn into_slice(self) -> &'a [T] {
        // SAFETY: push advances len only after writing the slot.
        unsafe { self.items[..self.len].assume_init_ref() }
    }

    /// Skip intermediate blocks only when ordinary pushes would need them.
    /// Keep the same doubling sequence for any pushes beyond the minimum.
    pub(crate) fn skip_growth(&mut self, scratch: &mut Scratch<'a>, minimum: usize) -> Result<(), Full> {
        let mut capacity = self.items.len().saturating_mul(2).max(1);
        if minimum <= capacity { return Ok(()); }
        while capacity < minimum {
            capacity = capacity.saturating_mul(2);
        }
        let next = scratch.reserve(capacity)?;
        next[..self.len].copy_from_slice(&self.items[..self.len]);
        self.items = next;
        Ok(())
    }

    /// Appends a value, growing in the arena when the list is full.
    pub fn push(&mut self, scratch: &mut Scratch<'a>, value: T) -> Result<(), Full> {
        if self.len == self.items.len() {
            let double = self.len.saturating_mul(2).max(1);
            let next = scratch.reserve(double)?;
            next[..self.len].copy_from_slice(self.items);
            self.items = next;
        }
        self.items[self.len].write(value);
        self.len += 1;
        Ok(())
    }
}

impl<'a> ScratchVec<'a, u8> {
    pub(crate) fn append_bytes(&mut self, scratch: &mut Scratch<'a>, bytes: &[u8]) -> Result<(), Full> {
        let end = self.len.checked_add(bytes.len()).ok_or(Full { needed: usize::MAX })?;
        if end > self.items.len() {
            let capacity = end.max(4).checked_next_power_of_two().ok_or(Full { needed: usize::MAX })?;
            let next = scratch.reserve(capacity)?;
            next[..self.len].copy_from_slice(&self.items[..self.len]);
            self.items = next;
        }
        self.items[self.len..end].write_copy_of_slice(bytes);
        self.len = end;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appending_text_skips_intermediate_blocks_and_keeps_the_prefix_on_failure() {
        let mut buffer = [0xff; 36];
        let mut scratch = Scratch::new(&mut buffer);
        let mut bytes = ScratchVec::with_capacity(&mut scratch, 0).unwrap();
        bytes.append_bytes(&mut scratch, b"a").unwrap();
        bytes.append_bytes(&mut scratch, b"bcd").unwrap();
        bytes.append_bytes(&mut scratch, b"efghijklmnopqrstuvwxyz").unwrap();
        assert_eq!(scratch.remaining(), 0);
        assert_eq!(bytes.append_bytes(&mut scratch, b"1234567"), Err(Full { needed: 100 }));
        assert_eq!(bytes.into_slice(), b"abcdefghijklmnopqrstuvwxyz");
    }

    #[test]
    fn zero_capacity_grows_and_exposes_only_written_references() {
        let mut buffer = [0xff; 192];
        let mut scratch = Scratch::new(&mut buffer);
        let mut list = ScratchVec::with_capacity(&mut scratch, 0).unwrap();
        for text in ["a", "b", "c"] {
            list.push(&mut scratch, text).unwrap();
        }
        list.as_mut_slice()[1] = "changed";
        assert_eq!(scratch.put_slice(list.into_slice()).unwrap(), &["a", "changed", "c"]);
    }

    #[test]
    fn invalid_alignment_and_oversize_requests_leave_the_arena_intact() {
        let mut buffer = [0; 8];
        let mut scratch = Scratch::new(&mut buffer);
        scratch.alloc(1, 1).unwrap();
        assert!(scratch.alloc(1, 3).is_err());
        assert!(scratch.alloc(1, 0).is_err());
        assert_eq!(scratch.alloc(usize::MAX, 1).unwrap_err().needed, usize::MAX);
        assert_eq!(scratch.used(), 1);
    }

    #[test]
    fn init_with_writes_every_value_before_any_is_exposed() {
        let mut buffer = [0xff; 16];
        let mut scratch = Scratch::new(&mut buffer);
        let values: &mut [u32] = scratch.init_with(4, |at| at as u32 * 3).unwrap();
        assert_eq!(&values[..], [0, 3, 6, 9]);
        assert_eq!(scratch.init_with::<u32>(1, |_| 0).unwrap_err().needed, 20);
    }

    #[test]
    fn a_full_arena_reports_what_it_needed_and_keeps_working() {
        let mut buffer = [0u8; 10];
        let mut scratch = Scratch::new(&mut buffer);
        assert_eq!(scratch.alloc(6, 1).unwrap().len(), 6);
        let full = scratch.alloc(8, 1).unwrap_err();
        assert_eq!(full.needed, 14);
        let mut temporary = scratch.temporary();
        temporary.alloc(3, 1).unwrap().fill(1);
        assert_eq!(temporary.alloc(5, 1).unwrap_err(), full);
        let last = scratch.alloc(4, 1).unwrap();
        last.copy_from_slice(&[9, 8, 7, 6]);
        assert_eq!(&buffer[..], &[0, 0, 0, 0, 0, 0, 9, 8, 7, 6]);
    }

    #[test]
    fn alignment_and_reset_return_the_same_bytes() {
        let mut buffer = [0u8; 64];
        let mut scratch = Scratch::new(&mut buffer);
        let mark = scratch.mark();
        assert_eq!(scratch.remaining(), 64);
        let a = scratch.alloc(3, 1).unwrap();
        a.copy_from_slice(&[1, 2, 3]);
        let b = scratch.reserve::<u32>(2).unwrap();
        assert_eq!(b.as_ptr() as usize % 4, 0);
        assert!(scratch.used() > 11);
        let used = scratch.used();
        // SAFETY: `a` and `b` are not read after this point.
        unsafe { scratch.reset_to(mark) };
        assert_eq!(scratch.used(), 0);
        assert_eq!(scratch.remaining(), 64);
        let again = scratch.alloc(used, 1).unwrap();
        again.fill(0);
    }

    #[test]
    fn a_list_grows_and_keeps_its_values() {
        let mut buffer = [0u8; 256];
        let mut scratch = Scratch::new(&mut buffer);
        let mut list = ScratchVec::<u32>::new(&mut scratch).unwrap();
        for value in 0..20u32 {
            list.push(&mut scratch, value).unwrap();
        }
        assert_eq!(list.into_slice(), &(0..20).collect::<Vec<u32>>());
    }
}
