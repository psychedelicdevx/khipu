use std::borrow::Cow;
use std::ops::Range;
use std::rc::Rc;

use crate::value::{Instance, Value};

pub(super) struct Body(Rc<Vec<u8>>);

impl Body {
    pub(super) fn of(request: &Instance) -> Body {
        let named = |name: &str| {
            let at = request.def.fields.iter().position(|f| &**f == name)?;
            request.field(at)
        };
        match (named("bytes"), named("body")) {
            (Some(Value::Bytes(bytes)), _) if !bytes.is_empty() => Body(bytes),
            (_, Some(Value::Str(text))) => Body(Rc::new(text.as_bytes().to_vec())),
            _ => Body(Rc::default()),
        }
    }

    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn read(&self, range: Range<usize>) -> Result<Cow<'_, [u8]>, String> {
        Ok(Cow::Borrowed(&self.0[range]))
    }

    pub(super) fn find(&self, wanted: &[u8], from: usize) -> Result<Option<usize>, String> {
        Ok(position(&self.0[from..], wanted).map(|at| from + at))
    }

    pub(super) fn hold(&self, range: Range<usize>) -> Value {
        Value::Bytes(Rc::new(self.0[range].to_vec()))
    }
}

fn position(bytes: &[u8], wanted: &[u8]) -> Option<usize> {
    let mut from = 0;
    while let Some(at) = bytes[from..].iter().position(|byte| *byte == wanted[0]) {
        if bytes[from + at..].starts_with(wanted) {
            return Some(from + at);
        }
        from += at + 1;
    }
    None
}
