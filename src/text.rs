use std::alloc::{Layout, alloc, dealloc, handle_alloc_error, realloc};
use std::cell::Cell;
use std::fmt;
use std::ptr::NonNull;

#[repr(C)]
struct Head {
    owners: Cell<u32>,
    steps: Cell<u32>,
    len: Cell<usize>,
}

const HEAD: usize = size_of::<Head>();
const STEP: usize = 16;

pub struct Text(NonNull<Head>);

fn steps(bytes: usize) -> u32 {
    u32::try_from(bytes.div_ceil(STEP)).expect("a string is at most 64 GB")
}

fn layout(steps: u32) -> Layout {
    Layout::from_size_align(HEAD + steps as usize * STEP, align_of::<Head>())
        .expect("a string fits in memory")
}

impl Text {
    #[must_use]
    pub fn with_capacity(bytes: usize) -> Text {
        let steps = steps(bytes);
        let layout = layout(steps);
        // SAFETY: the layout holds at least a `Head`, so its size is not zero.
        let block = unsafe { alloc(layout) }.cast::<Head>();
        let block = NonNull::new(block).unwrap_or_else(|| handle_alloc_error(layout));
        // SAFETY: the block is new, large enough for a `Head` and aligned for one.
        unsafe {
            block.write(Head {
                owners: Cell::new(1),
                steps: Cell::new(steps),
                len: Cell::new(0),
            });
        }
        Text(block)
    }

    fn head(&self) -> &Head {
        // SAFETY: the block starts with the `Head` that `with_capacity` wrote, and is
        // freed only when the last owner is dropped. Its fields are `Cell`s, and a
        // `Text` stays on one thread, since `NonNull` is not `Send`.
        unsafe { self.0.as_ref() }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        // SAFETY: the first `len` bytes after the head were copied there from whole
        // `str`s by `push_str`. Only `push_str` and `clear` change them, through
        // `&mut self` and when there is no other owner, so none is borrowed then.
        unsafe {
            let bytes = self.0.as_ptr().cast::<u8>().add(HEAD);
            std::str::from_utf8_unchecked(std::slice::from_raw_parts(bytes, self.head().len.get()))
        }
    }

    #[must_use]
    pub fn capacity(&self) -> usize {
        self.head().steps.get() as usize * STEP
    }

    #[must_use]
    pub fn is_shared(&self) -> bool {
        self.head().owners.get() > 1
    }

    pub fn clear(&mut self) {
        if self.is_shared() {
            *self = Text::with_capacity(0);
        }
        self.head().len.set(0);
    }

    pub fn reserve(&mut self, more: usize) {
        let want = self.len() + more;
        if self.is_shared() {
            let mut own = Text::with_capacity(want);
            own.push_str(self);
            *self = own;
        } else if want > self.capacity() {
            self.grow(want.max(self.capacity() * 2));
        }
    }

    #[cold]
    fn grow(&mut self, bytes: usize) {
        let steps = steps(bytes);
        let new = layout(steps);
        // SAFETY: the block was allocated with the layout of its own `steps`, and
        // `reserve` calls this only for its one owner, so no other pointer is left
        // behind when it moves.
        let block = unsafe {
            realloc(
                self.0.as_ptr().cast(),
                layout(self.head().steps.get()),
                new.size(),
            )
        };
        self.0 = NonNull::new(block.cast()).unwrap_or_else(|| handle_alloc_error(new));
        self.head().steps.set(steps);
    }

    pub fn push_str(&mut self, more: &str) {
        self.reserve(more.len());
        let len = self.len();
        // SAFETY: after `reserve` this is the only owner and `more` fits behind the
        // text. `more` is not in this block, which `&mut self` borrows alone.
        unsafe {
            let end = self.0.as_ptr().cast::<u8>().add(HEAD + len);
            end.copy_from_nonoverlapping(more.as_ptr(), more.len());
        }
        self.head().len.set(len + more.len());
    }
}

impl Clone for Text {
    fn clone(&self) -> Text {
        let owners = &self.head().owners;
        if owners.get() == u32::MAX {
            std::process::abort();
        }
        owners.set(owners.get() + 1);
        Text(self.0)
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        let owners = self.head().owners.get() - 1;
        self.head().owners.set(owners);
        if owners == 0 {
            // SAFETY: this was the last owner, and the block was allocated with the
            // layout of its own `steps`.
            unsafe { dealloc(self.0.as_ptr().cast(), layout(self.head().steps.get())) };
        }
    }
}

impl std::ops::Deref for Text {
    type Target = str;

    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl From<&str> for Text {
    fn from(text: &str) -> Text {
        let mut made = Text::with_capacity(text.len());
        made.push_str(text);
        made
    }
}

impl PartialEq for Text {
    fn eq(&self, other: &Text) -> bool {
        self.as_str() == other.as_str()
    }
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self)
    }
}

impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl fmt::Write for Text {
    fn write_str(&mut self, more: &str) -> fmt::Result {
        self.push_str(more);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_text_is_copied_before_it_changes() {
        let mut a = Text::from("añb");
        let b = a.clone();
        assert!(a.is_shared() && b.is_shared());
        a.push_str("🦙");
        assert_eq!((a.as_str(), b.as_str()), ("añb🦙", "añb"));
        assert!(!a.is_shared() && !b.is_shared());

        let c = a.clone();
        a.clear();
        assert_eq!((a.as_str(), c.as_str()), ("", "añb🦙"));
    }

    #[test]
    fn an_empty_text_has_no_room_and_can_grow() {
        let mut text = Text::from("");
        assert_eq!((text.as_str(), text.capacity()), ("", 0));
        text.push_str("");
        assert_eq!(text.capacity(), 0);
        for _ in 0..100 {
            text.push_str("é");
        }
        assert_eq!(text.as_str(), "é".repeat(100));
    }

    #[test]
    fn appending_grows_the_room_by_doubling() {
        let mut text = Text::from("x");
        let mut moves = 0;
        for _ in 0..1_000_000 {
            let room = text.capacity();
            text.push_str("ab");
            moves += usize::from(text.capacity() != room);
        }
        assert_eq!(text.len(), 2_000_001);
        assert!(moves < 20, "{moves} moves for a million appends");
    }

    #[test]
    fn a_text_of_any_length_reads_back() {
        for size in (0..200).chain([4095, 4096, 4097, 100_000]) {
            let source: String = ('a'..='z').cycle().take(size).collect();
            let text = Text::from(source.as_str());
            assert_eq!(text.as_str(), source);
            assert!(text.capacity() < size + STEP);
            let mut longer = text.clone();
            longer.push_str(&source);
            assert_eq!(longer.as_str(), source.repeat(2));
            assert_eq!(text.as_str(), source);
        }
    }
}
