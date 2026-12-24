pub mod marked {
    use std::cell::{Cell, UnsafeCell};
    use std::ops::Deref;
    use std::ptr::NonNull;

    const SHARED: u32 = 1 << 31;

    struct Block<T> {
        strong: Cell<u32>,
        weak: Cell<u32>,
        value: UnsafeCell<std::mem::ManuallyDrop<T>>,
    }

    pub struct Rc<T>(NonNull<Block<T>>);
    pub struct Weak<T>(NonNull<Block<T>>);

    impl<T> Rc<T> {
        pub fn new(value: T) -> Self {
            let block = Block {
                strong: Cell::new(1),
                weak: Cell::new(1),
                value: UnsafeCell::new(std::mem::ManuallyDrop::new(value)),
            };
            Rc(NonNull::from(Box::leak(Box::new(block))))
        }
        #[inline(always)]
        fn block(&self) -> &Block<T> {
            // SAFETY: an `Rc` owns one strong count, so the block is still there.
            unsafe { self.0.as_ref() }
        }
        #[allow(dead_code)]
        pub fn share(&self) {
            self.block().strong.set(SHARED);
        }
        pub fn downgrade(this: &Self) -> Weak<T> {
            let block = this.block();
            if block.strong.get() & SHARED == 0 {
                block.weak.set(block.weak.get() + 1);
            }
            Weak(this.0)
        }
        #[inline(never)]
        fn free(&mut self) {
            // SAFETY: the last strong count is gone, so nobody else can reach the value.
            unsafe { std::mem::ManuallyDrop::drop(&mut *self.block().value.get()) };
            drop(Weak(self.0));
        }
    }

    impl<T> Clone for Rc<T> {
        #[inline(always)]
        fn clone(&self) -> Self {
            let strong = &self.block().strong;
            if strong.get() & SHARED == 0 {
                strong.set(strong.get() + 1);
            }
            Rc(self.0)
        }
    }

    impl<T> Drop for Rc<T> {
        #[inline(always)]
        fn drop(&mut self) {
            let strong = &self.block().strong;
            let count = strong.get();
            if count & SHARED == 0 {
                strong.set(count - 1);
                if count == 1 {
                    self.free();
                }
            }
        }
    }

    impl<T> Deref for Rc<T> {
        type Target = T;
        #[inline(always)]
        fn deref(&self) -> &T {
            // SAFETY: as in `block`, and the value is only dropped with the last strong count.
            unsafe { &*self.block().value.get() }
        }
    }

    impl<T> Weak<T> {
        pub fn strong_count(&self) -> usize {
            // SAFETY: a `Weak` owns one weak count, so the block is still there.
            unsafe { self.0.as_ref() }.strong.get() as usize
        }
    }

    impl<T> Drop for Weak<T> {
        fn drop(&mut self) {
            // SAFETY: as in `strong_count`. The last weak count frees the block.
            let block = unsafe { self.0.as_ref() };
            if block.strong.get() & SHARED != 0 {
                return;
            }
            block.weak.set(block.weak.get() - 1);
            if block.weak.get() == 0 {
                drop(unsafe { Box::from_raw(self.0.as_ptr()) });
            }
        }
    }

    pub struct Guarded<T> {
        flag: Cell<isize>,
        value: UnsafeCell<T>,
    }

    pub const FROZEN: isize = isize::MAX;

    impl<T> Guarded<T> {
        pub fn new(value: T) -> Self {
            Guarded {
                flag: Cell::new(0),
                value: UnsafeCell::new(value),
            }
        }
        #[inline(always)]
        pub fn read<R>(&self, f: impl FnOnce(&T) -> R) -> R {
            let flag = self.flag.get();
            if flag == FROZEN {
                // SAFETY: a frozen value is never written to.
                return f(unsafe { &*self.value.get() });
            }
            assert!(flag >= 0, "already borrowed");
            self.flag.set(flag + 1);
            // SAFETY: the flag says that nobody writes until it is taken back below.
            let result = f(unsafe { &*self.value.get() });
            self.flag.set(self.flag.get() - 1);
            result
        }
        #[inline(always)]
        pub fn write<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
            assert!(self.flag.get() == 0, "already borrowed or shared");
            self.flag.set(-1);
            // SAFETY: the flag was zero, so nobody reads or writes until it is set back below.
            let result = f(unsafe { &mut *self.value.get() });
            self.flag.set(0);
            result
        }
    }
}
