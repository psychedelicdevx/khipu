use std::alloc::{Layout, alloc, dealloc, handle_alloc_error, realloc};
use std::cell::Cell;
use std::fmt::Write;
use std::hint::black_box;
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::Instant;

trait Text: Clone {
    fn room(size: usize) -> Self;
    fn copy(text: &str) -> Self;
    fn take(text: String) -> Self;
    fn push(&mut self, more: &str);
    fn read(&self) -> &str;
}

impl Text for Rc<String> {
    fn room(size: usize) -> Self {
        Rc::new(String::with_capacity(size))
    }
    fn copy(text: &str) -> Self {
        Rc::new(text.to_string())
    }
    fn take(text: String) -> Self {
        Rc::new(text)
    }
    fn push(&mut self, more: &str) {
        Rc::make_mut(self).push_str(more);
    }
    fn read(&self) -> &str {
        self
    }
}

const SHORT: usize = 30;

#[derive(Clone)]
enum Inline {
    Short(u8, [u8; SHORT]),
    Long(String),
}

impl Text for Rc<Inline> {
    fn room(size: usize) -> Self {
        Rc::new(if size <= SHORT {
            Inline::Short(0, [0; SHORT])
        } else {
            Inline::Long(String::with_capacity(size))
        })
    }
    fn copy(text: &str) -> Self {
        let mut made = Self::room(text.len());
        made.push(text);
        made
    }
    fn take(text: String) -> Self {
        if text.len() <= SHORT {
            return Self::copy(&text);
        }
        Rc::new(Inline::Long(text))
    }
    fn push(&mut self, more: &str) {
        let inner = Rc::make_mut(self);
        match inner {
            Inline::Long(text) => text.push_str(more),
            Inline::Short(len, bytes) => {
                let at = *len as usize;
                if let Some(free) = bytes.get_mut(at..at + more.len()) {
                    free.copy_from_slice(more.as_bytes());
                    *len += more.len() as u8;
                } else {
                    let mut text = String::with_capacity((at + more.len()) * 2);
                    text.push_str(std::str::from_utf8(&bytes[..at]).unwrap());
                    text.push_str(more);
                    *inner = Inline::Long(text);
                }
            }
        }
    }
    fn read(&self) -> &str {
        match &**self {
            Inline::Long(text) => text,
            Inline::Short(len, bytes) => std::str::from_utf8(&bytes[..*len as usize]).unwrap(),
        }
    }
}

#[repr(C)]
struct Head {
    owners: Cell<u32>,
    steps: u32,
    len: usize,
}

const HEAD: usize = size_of::<Head>();

struct One(NonNull<Head>);

impl One {
    fn layout(steps: u32) -> Layout {
        Layout::from_size_align(HEAD + steps as usize * 16, 16).unwrap()
    }
    fn head(&self) -> &Head {
        unsafe { self.0.as_ref() }
    }
    fn grow(&mut self, want: usize) {
        let head = self.head();
        let steps = (want.max(head.steps as usize * 32)).div_ceil(16) as u32;
        let old = Self::layout(head.steps);
        let new = Self::layout(steps);
        let block = unsafe { realloc(self.0.as_ptr().cast(), old, new.size()) };
        self.0 = NonNull::new(block.cast()).unwrap_or_else(|| handle_alloc_error(new));
        unsafe { self.0.as_mut().steps = steps };
    }
}

impl Clone for One {
    fn clone(&self) -> Self {
        let owners = &self.head().owners;
        owners.set(owners.get().checked_add(1).unwrap());
        One(self.0)
    }
}

impl Drop for One {
    fn drop(&mut self) {
        let head = self.head();
        head.owners.set(head.owners.get() - 1);
        if head.owners.get() == 0 {
            let layout = Self::layout(head.steps);
            unsafe { dealloc(self.0.as_ptr().cast(), layout) };
        }
    }
}

impl Text for One {
    fn room(size: usize) -> Self {
        let steps = size.div_ceil(16) as u32;
        let layout = Self::layout(steps);
        let block = unsafe { alloc(layout) }.cast::<Head>();
        let block = NonNull::new(block).unwrap_or_else(|| handle_alloc_error(layout));
        unsafe {
            block.write(Head {
                owners: Cell::new(1),
                steps,
                len: 0,
            });
        }
        One(block)
    }
    fn copy(text: &str) -> Self {
        let mut made = Self::room(text.len());
        made.push(text);
        made
    }
    fn take(text: String) -> Self {
        Self::copy(&text)
    }
    fn push(&mut self, more: &str) {
        let len = self.head().len;
        if self.head().owners.get() > 1 {
            let mut own = Self::room(len + more.len());
            own.push(self.read());
            *self = own;
        } else if len + more.len() > self.head().steps as usize * 16 {
            self.grow(len + more.len());
        }
        unsafe {
            let free = self.0.as_ptr().cast::<u8>().add(HEAD + len);
            free.copy_from_nonoverlapping(more.as_ptr(), more.len());
            self.0.as_mut().len = len + more.len();
        }
    }
    fn read(&self) -> &str {
        unsafe {
            let bytes = self.0.as_ptr().cast::<u8>().add(HEAD);
            std::str::from_utf8_unchecked(std::slice::from_raw_parts(bytes, self.head().len))
        }
    }
}

fn once<T: Text>(what: &str, size: usize) -> f64 {
    let source: String = ('a'..='z').cycle().take(size).collect();
    let turns = 40_000;
    let kept: Vec<T> = (0..1000).map(|_| T::copy(&source)).collect();
    let mut many: Vec<T> = Vec::with_capacity(turns);
    let start = Instant::now();
    match what {
        "make" => {
            for _ in 0..turns {
                many.push(T::copy(black_box(&source)));
            }
        }
        "take" => {
            for _ in 0..turns {
                many.push(T::take(black_box(&source).to_string()));
            }
        }
        "churn" => {
            for _ in 0..turns {
                black_box(T::copy(black_box(&source)));
            }
        }
        "join" => {
            let half = &source[..size / 2];
            for _ in 0..turns {
                let mut text = T::room(size);
                text.push(black_box(half));
                text.push(black_box(half));
                many.push(text);
            }
        }
        "compare" => {
            let mut same = 0;
            for at in 0..turns {
                let (a, b) = (&kept[at % 1000], &kept[(at * 7 + 1) % 1000]);
                same += usize::from(black_box(a).read() == black_box(b).read());
            }
            black_box(same);
        }
        "slice" => {
            for at in 0..turns {
                let whole = black_box(&kept[at % 1000]).read();
                many.push(T::copy(&whole[size / 4..size / 4 + size / 2]));
            }
        }
        "share" => {
            for at in 0..turns {
                many.push(black_box(&kept[at % 1000]).clone());
            }
        }
        "drop" => {
            for _ in 0..turns {
                many.push(T::copy(&source));
            }
            let start = Instant::now();
            drop(many);
            return start.elapsed().as_nanos() as f64 / turns as f64;
        }
        "append" => {
            let mut text = T::room(0);
            for _ in 0..turns {
                text.push(black_box(&source));
            }
            black_box(text.read().len());
        }
        _ => panic!("unknown: {what}"),
    }
    let time = start.elapsed().as_nanos() as f64 / turns as f64;
    black_box(&many);
    time
}

fn main() {
    let ways: [(&str, fn(&str, usize) -> f64); 3] = [
        ("two", once::<Rc<String>>),
        ("inline", once::<Rc<Inline>>),
        ("one", once::<One>),
    ];
    let whats = ["make", "take", "churn", "join", "compare", "slice", "share", "drop", "append"];
    let mut line = String::new();
    for what in whats {
        for size in [8, 16, 24, 48, 96, 1000] {
            let mut times = [vec![], vec![], vec![]];
            for round in 0..22 {
                for at in 0..3 {
                    let way = (at + round) % 3;
                    let time = ways[way].1(what, size);
                    if round > 0 {
                        times[way].push(time);
                    }
                }
            }
            write!(line, "{what:8} {size:5}").unwrap();
            for (at, (name, _)) in ways.iter().enumerate() {
                let times = &mut times[at];
                times.sort_by(f64::total_cmp);
                write!(
                    line,
                    "   {name} {:6.1} ({:.1} to {:.1})",
                    times[times.len() / 2],
                    times[0],
                    times[times.len() - 1]
                )
                .unwrap();
            }
            println!("{line}");
            line.clear();
        }
    }
}
