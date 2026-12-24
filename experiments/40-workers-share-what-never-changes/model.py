"""model.py <folder>: writes plain.rs, atomic.rs, marked.rs and lazy.rs there, four versions of
the interpreter of experiment 28, and builds each. In plain a value is counted by `Rc`. In
atomic by `Arc`. In marked by a count whose top bit means "never counted", with a borrow flag
that has a value for "never written to". In lazy a list has one more form, items that are
unpacked when they are read, which these programs never make."""

import pathlib
import subprocess
import sys

here = pathlib.Path(__file__).resolve().parent
out = pathlib.Path(sys.argv[1])
source = (here.parent / "28-eight-byte-values/model.rs").read_text()


def change(text, *pairs):
    for old, new in pairs:
        assert old in text, old
        text = text.replace(old, new)
    return text


start = source.index("const STR: u64 = 0;")
end = source.index("#[derive(Clone, Copy)]\nenum Code {")
special = source.index("fn special<B: Bits>() {")
after = source.index("fn time<W: Word>(name: &str) {")
main = source.index("fn main() {")
base = source[:start] + source[end:special] + source[after:main] + """fn main() {
    let args: Vec<String> = std::env::args().collect();
    assert_eq!(size_of::<Plain<Checked, 1>>(), 16);
    time::<Plain<Checked, 1>>(args[2].as_str());
}
"""

atomic = change(
    base,
    ("use std::rc::{Rc, Weak};\nuse std::sync::Arc;", "use std::sync::{Arc, Arc as Rc, Weak};"),
)

marked = change(
    base,
    ("use std::rc::{Rc, Weak};", "use marked::{Guarded, Rc, Weak};\nuse std::rc::Rc as Std;"),
    ("type Shape = Rc<[Rc<str>]>;", "type Shape = Std<[Std<str>]>;"),
    ("Rc::ptr_eq(known, shape)", "Std::ptr_eq(known, shape)"),
    ("Some((Rc::clone(shape), at as u32))", "Some((Std::clone(shape), at as u32))"),
    ("shape: Rc::clone(shape),", "shape: Std::clone(shape),"),
    ("names.iter().map(|name| Rc::from(*name))", "names.iter().map(|name| Std::from(*name))"),
    ("impl<T> Place<T> for RefCell<T> {", "impl<T> Place<T> for Guarded<T> {"),
    ("        RefCell::new(value)\n", "        Guarded::new(value)\n"),
    ("        f(&self.borrow())\n", "        Guarded::read(self, f)\n"),
    ("        f(&mut self.borrow_mut())\n", "        Guarded::write(self, f)\n"),
    ("    type Of<T> = RefCell<T>;", "    type Of<T> = Guarded<T>;"),
) + (here / "marked.rs").read_text()

lazy = change(
    base,
    ("    Range(i64, i64),\n}", "    Range(i64, i64),\n    Packed(Box<Packed<W>>),\n}\n\nstruct Packed<W> {\n    made: RefCell<Vec<Option<W>>>,\n    make: fn(usize) -> W,\n}"),
    (
        "                (from + (at as i64) < *to).then(|| W::number((from + at as i64) as f64))\n            }\n",
        """                (from + (at as i64) < *to).then(|| W::number((from + at as i64) as f64))
            }
            List::Packed(packed) => {
                let mut made = packed.made.borrow_mut();
                let place = made.get_mut(at)?;
                Some(place.get_or_insert_with(|| (packed.make)(at)).clone())
            }
""",
    ),
)

for name, text in (("plain", base), ("atomic", atomic), ("marked", marked), ("lazy", lazy)):
    path = out / f"{name}.rs"
    path.write_text(text)
    subprocess.run(
        ["rustc", "-A", "warnings", "--edition", "2024", "-C", "opt-level=3", "-C", "panic=abort", "-C", "codegen-units=1", "-o", out / name, path],
        check=True,
    )
