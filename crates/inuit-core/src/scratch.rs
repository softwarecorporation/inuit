//! A bump arena over memory the caller owns.
//!
//! Every part of the core that needs memory takes a `Scratch`. Nothing in the
//! core calls a global allocator, so a guest with no allocator can run it.
//! When the arena runs out, the call returns [`Full`], which says how many
//! bytes the arena needed at that moment. The caller can retry with a bigger
//! buffer.
//!
//! Memory comes back in one way only: everything allocated after a
//! [`Scratch::mark`] is freed by [`Scratch::reset_to`]. Nothing allocated after
//! the mark may be used after that.

// The arena is the one place in the core that turns a pointer into a slice.
#![allow(unsafe_code)]

use core::marker::PhantomData;
use core::mem;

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

    /// A place to return to later with [`Self::reset_to`].
    pub fn mark(&self) -> Mark {
        Mark(self.used())
    }

    /// Frees everything allocated after `mark`.
    ///
    /// # Safety
    ///
    /// Nothing allocated after `mark` may be used after this call.
    pub unsafe fn reset_to(&mut self, mark: Mark) {
        if mark.0 <= self.used() {
            self.next = self.start.wrapping_add(mark.0);
        }
    }

    /// Hands out `len` bytes aligned to `align`.
    pub fn alloc(&mut self, len: usize, align: usize) -> Result<&'a mut [u8], Full> {
        let align = align.max(1);
        let skip = self.next.align_offset(align);
        if skip == usize::MAX {
            return Err(Full { needed: self.used() + align + len });
        }
        let start = self.next.wrapping_add(skip);
        if start > self.end || len > self.end as usize - start as usize {
            return Err(Full { needed: self.used() + skip + len });
        }
        self.next = start.wrapping_add(len);
        // SAFETY: `start..start + len` is inside the buffer and was never
        // handed out before, because `next` only moves forward until a reset,
        // which is the caller's side of the contract.
        Ok(unsafe { core::slice::from_raw_parts_mut(start, len) })
    }

    /// Hands out room for `len` values of `T`.
    pub fn alloc_slice<T>(&mut self, len: usize) -> Result<&'a mut [T], Full> {
        let bytes = len
            .checked_mul(mem::size_of::<T>())
            .ok_or(Full { needed: usize::MAX })?;
        let out = self.alloc(bytes, mem::align_of::<T>())?;
        // SAFETY: the block is aligned for `T` and is `len * size_of::<T>()`
        // bytes long. Its values are uninitialized: the caller must write every
        // value before reading any.
        Ok(unsafe { core::slice::from_raw_parts_mut(out.as_mut_ptr() as *mut T, len) })
    }

    /// Copies plain values into the arena.
    pub fn put_slice<T: Copy>(&mut self, values: &[T]) -> Result<&'a [T], Full> {
        Ok(self.put_slice_mut(values)?)
    }

    /// Copies plain values into the arena and hands them out as mutable.
    pub fn put_slice_mut<T: Copy>(&mut self, values: &[T]) -> Result<&'a mut [T], Full> {
        let out = self.alloc_slice::<T>(values.len())?;
        out.clone_from_slice(values);
        Ok(out)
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
    items: &'a mut [T],
    len: usize,
}

impl<'a, T: Copy> ScratchVec<'a, T> {
    /// A list with room for `capacity` values.
    pub fn with_capacity(scratch: &mut Scratch<'a>, capacity: usize) -> Result<Self, Full> {
        Ok(Self { items: scratch.alloc_slice(capacity)?, len: 0 })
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

    /// The values in the list.
    pub fn as_slice(&self) -> &[T] {
        &self.items[..self.len]
    }

    /// The values in the list, to change in place.
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        &mut self.items[..self.len]
    }

    /// The values in the list. The list cannot be used afterwards.
    pub fn into_slice(self) -> &'a [T] {
        &self.items[..self.len]
    }

    /// Appends a value, growing in the arena when the list is full.
    pub fn push(&mut self, scratch: &mut Scratch<'a>, value: T) -> Result<(), Full> {
        if self.len == self.items.len() {
            let double = self.items.len().saturating_mul(2);
            let next = scratch.alloc_slice::<T>(double)?;
            next[..self.len].clone_from_slice(&self.items[..self.len]);
            next[self.len] = value;
            self.len += 1;
            self.items = next;
            return Ok(());
        }
        self.items[self.len] = value;
        self.len += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_arena_reports_what_it_needed_and_keeps_working() {
        let mut buffer = [0u8; 10];
        let mut scratch = Scratch::new(&mut buffer);
        assert_eq!(scratch.alloc(6, 1).unwrap().len(), 6);
        let full = scratch.alloc(8, 1).unwrap_err();
        assert_eq!(full.needed, 14);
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
        let b = scratch.alloc_slice::<u32>(2).unwrap();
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
