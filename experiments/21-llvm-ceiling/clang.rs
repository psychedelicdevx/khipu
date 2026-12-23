use std::ffi::{CString, c_void};
use std::fmt::Write;
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::jit::{self, Entry};
use crate::kernel::{Arith, Cmp, Elem, Expr, Kernel, Kind, Stmt};

const HEAD: &str = "#include <stdint.h>
#include <math.h>
typedef struct { uint32_t depth, error, line, wrote; double index, length; double *globals; } Ctx;
typedef struct { char *data; double len; } Row;
void *khipu_helpers[3];
#define CTX Ctx *restrict c
static inline double rem_(double a, double b) {
  if (a == trunc(a) && b == trunc(b) && fabs(a) < 0x1p53 && fabs(b) < 0x1p53 && b != 0.0)
    return copysign((double)((int64_t)a % (int64_t)b), a);
  return ((double (*)(double, double))khipu_helpers[0])(a, b);
}
";

fn ty(kind: Kind) -> &'static str {
    match kind {
        Kind::Num | Kind::None => "double",
        Kind::Bool => "uint8_t",
        _ => "char *",
    }
}

fn number(n: f64) -> String {
    if n.is_nan() {
        "NAN".into()
    } else if n.is_infinite() {
        if n > 0.0 { "INFINITY" } else { "(-INFINITY)" }.into()
    } else {
        format!("({n:?})")
    }
}

struct Emit<'a> {
    out: String,
    kernel: &'a Kernel,
    kernels: &'a [Kernel],
    next: usize,
    loops: Vec<usize>,
}

impl Emit<'_> {
    fn id(&mut self) -> usize {
        self.next += 1;
        self.next
    }

    fn line(&mut self, text: &str) {
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn temp(&mut self, ty: &str, value: &str) -> String {
        let name = format!("t{}", self.id());
        self.line(&format!("{ty} {name} = {value};"));
        name
    }

    fn scalar(&mut self, expr: &Expr) -> Result<String, String> {
        Ok(self.expression(expr)?.swap_remove(0))
    }

    fn failed(&self) -> String {
        let returns = self.kernel.flat_returns();
        returns.iter().enumerate().fold(String::new(), |mut text, (at, kind)| {
            let _ = write!(text, "r{at} = {}; ", if *kind == Kind::Bool { "0" } else { "NAN" });
            text
        })
    }

    fn in_range(&mut self, len: &str, index: &str, line: u32) {
        let failed = self.failed();
        self.line(&format!(
            "if (!(({index} == trunc({index})) & ({index} >= 0.0) & ({index} < {len}))) {{ c->error = {}; c->line = {line}; c->index = {index}; c->length = {len}; {failed}goto out; }}",
            jit::OUT_OF_RANGE
        ));
    }

    fn item(&mut self, list: u32, index: &str, offset: u32, line: Option<u32>) -> (String, Kind) {
        let Kind::List(Elem::Struct(layout)) = self.kernel.locals[list as usize] else {
            unreachable!()
        };
        let fields = &self.kernel.layouts[layout as usize].1;
        let (width, kind) = (fields.len(), fields[offset as usize].1);
        if let Some(line) = line {
            self.in_range(&format!("l{}", list + 2), index, line);
        }
        let data = list + 1;
        (format!("((double *)l{data})[(int64_t){index} * {width} + {offset}]"), kind)
    }

    fn cell(&mut self, base: u32, elem: Elem, index: &str, line: u32) -> String {
        self.in_range(&format!("l{}", base + 2), index, line);
        let ty = if elem == Elem::List { "Row" } else { ty(elem.kind()) };
        format!("(({ty} *)l{})[(int64_t){index}]", base + 1)
    }

    fn expression(&mut self, expr: &Expr) -> Result<Vec<String>, String> {
        Ok(vec![match expr {
            Expr::Num(n) => number(*n),
            Expr::Bool(flag) => u8::from(*flag).to_string(),
            Expr::Local(slot) => {
                let kind = self.kernel.locals[*slot as usize];
                if matches!(kind, Kind::List(_)) {
                    return Ok((0..3).map(|part| format!("l{}", slot + part)).collect());
                }
                self.temp(ty(kind), &format!("l{slot}"))
            }
            Expr::Global(at) => match self.kernel.globals[*at as usize].1 {
                Kind::Bool => self.temp("uint8_t", &format!("c->globals[{at}] != 0.0")),
                _ => self.temp("double", &format!("c->globals[{at}]")),
            },
            Expr::Struct(base, _) => {
                let count = self.kernel.struct_fields(*base).ok_or("struct")?.len() as u32;
                let mut out = Vec::new();
                for at in *base..*base + count {
                    out.push(self.temp(ty(self.kernel.locals[at as usize]), &format!("l{at}")));
                }
                return Ok(out);
            }
            Expr::GetField(base, offset) => {
                let slot = base + offset;
                self.temp(ty(self.kernel.locals[slot as usize]), &format!("l{slot}"))
            }
            Expr::ListLen(base) => self.temp("double", &format!("l{}", base + 2)),
            Expr::TextLen(_) => return Err("text".into()),
            Expr::ItemField(list, index, offset, line) => {
                let index = self.scalar(index)?;
                let (place, kind) = self.item(*list, &index, *offset, *line);
                match kind {
                    Kind::Bool => self.temp("uint8_t", &format!("{place} != 0.0")),
                    _ => self.temp("double", &place),
                }
            }
            Expr::IndexList(base, Elem::List, index, line) => {
                let index = self.scalar(index)?;
                let place = self.cell(*base, Elem::List, &index, *line);
                let row = self.temp("Row", &place);
                return Ok(vec!["0".into(), format!("{row}.data"), format!("{row}.len")]);
            }
            Expr::IndexRow(base, row, column, line) => {
                let row = self.scalar(row)?;
                let place = self.cell(*base, Elem::List, &row, *line);
                let row = self.temp("Row", &place);
                let column = self.scalar(column)?;
                self.in_range(&format!("{row}.len"), &column, *line);
                self.temp("double", &format!("((double *){row}.data)[(int64_t){column}]"))
            }
            Expr::IndexList(base, elem, index, line) => {
                let index = self.scalar(index)?;
                let place = self.cell(*base, *elem, &index, *line);
                self.temp(ty(elem.kind()), &place)
            }
            Expr::Neg(inner) => {
                let inner = self.scalar(inner)?;
                self.temp("double", &format!("-{inner}"))
            }
            Expr::Not(inner) => {
                let inner = self.scalar(inner)?;
                self.temp("uint8_t", &format!("{inner} ^ 1"))
            }
            Expr::Arith(op, left, right) => {
                let (left, right) = (self.scalar(left)?, self.scalar(right)?);
                let value = match op {
                    Arith::Add => format!("{left} + {right}"),
                    Arith::Sub => format!("{left} - {right}"),
                    Arith::Mul => format!("{left} * {right}"),
                    Arith::Div => format!("{left} / {right}"),
                    Arith::Rem => format!("rem_({left}, {right})"),
                };
                self.temp("double", &value)
            }
            Expr::Compare(cmp, _, left, right) => {
                let (left, right) = (self.scalar(left)?, self.scalar(right)?);
                let op = match cmp {
                    Cmp::Eq => "==",
                    Cmp::Ne => "!=",
                    Cmp::Lt => "<",
                    Cmp::Le => "<=",
                    Cmp::Gt => ">",
                    Cmp::Ge => ">=",
                };
                self.temp("uint8_t", &format!("{left} {op} {right}"))
            }
            Expr::And(left, right) | Expr::Or(left, right) => {
                let left = self.scalar(left)?;
                let value = self.temp("uint8_t", &left);
                let not = if matches!(expr, Expr::And(..)) { "" } else { "!" };
                self.line(&format!("if ({not}{value}) {{"));
                let right = self.scalar(right)?;
                self.line(&format!("{value} = {right}; }}"));
                value
            }
            Expr::Call(index, args) => {
                let mut values = vec!["c".to_string()];
                for arg in args {
                    values.extend(self.expression(arg)?);
                }
                let returns = self.kernels[*index as usize].flat_returns();
                let call = format!("k{index}({})", values.join(", "));
                let result = self.temp(&format!("R{index}"), &call);
                let failed = self.failed();
                self.line(&format!("if (c->error) {{ {failed}goto out; }}"));
                return Ok((0..returns.len()).map(|at| format!("{result}.r{at}")).collect());
            }
        }])
    }

    fn block(&mut self, block: &[Stmt]) -> Result<(), String> {
        block.iter().try_for_each(|stmt| self.statement(stmt))
    }

    fn statement(&mut self, stmt: &Stmt) -> Result<(), String> {
        match stmt {
            Stmt::Set(slot, value) => {
                for (at, value) in self.expression(value)?.iter().enumerate() {
                    self.line(&format!("l{} = {value};", *slot as usize + at));
                }
            }
            Stmt::SetGlobal(at, value) => {
                let value = self.scalar(value)?;
                self.line(&format!("c->globals[{at}] = {value};"));
            }
            Stmt::MakeStruct(base, fields) => {
                for (at, field) in fields.iter().enumerate() {
                    let value = self.scalar(field)?;
                    self.line(&format!("l{} = {value};", *base as usize + at));
                }
            }
            Stmt::SetField(base, offset, value) => {
                let value = self.scalar(value)?;
                self.line(&format!("l{} = {value};", base + offset));
            }
            Stmt::SetIndexList(base, elem, index, value, line) => {
                let (index, value) = (self.scalar(index)?, self.scalar(value)?);
                let place = self.cell(*base, *elem, &index, *line);
                self.line(&format!("{place} = {value}; c->wrote = 1;"));
            }
            Stmt::SetItemField(list, index, offset, value, line) => {
                let index = self.scalar(index)?;
                let (place, _) = self.item(*list, &index, *offset, *line);
                let value = self.scalar(value)?;
                self.line(&format!("{place} = {value}; c->wrote = 1;"));
            }
            Stmt::Push(base, elem, value) => {
                let value = self.scalar(value)?;
                let (helper, ty) = match elem {
                    Elem::Num => (1, "double"),
                    _ => (2, "uint64_t"),
                };
                let (data, len) = (base + 1, base + 2);
                self.line(&format!("l{data} = ((char *(*)(char *, {ty}))khipu_helpers[{helper}])(l{base}, {value}); l{len} = l{len} + 1.0; c->wrote = 1;"));
            }
            Stmt::ForList { list, elem, counter, var, body } => {
                let id = self.id();
                self.line(&format!("while (l{counter} < l{}) {{", list + 2));
                if !matches!(elem, Elem::Struct(_)) {
                    let ty = if *elem == Elem::List { "Row" } else { ty(elem.kind()) };
                    self.line(&format!("l{var} = (({ty} *)l{})[(int64_t)l{counter}];", list + 1));
                }
                self.loops.push(id);
                self.block(body)?;
                self.loops.pop();
                self.line(&format!("next{id}: l{counter} = l{counter} + 1.0; }} after{id}: ;"));
            }
            Stmt::For { counter, limit, var, body } => {
                let id = self.id();
                self.line(&format!("{{ int64_t i{id} = (int64_t)l{counter}, e{id} = (int64_t)l{limit}; for (; i{id} < e{id}; i{id}++) {{ l{var} = (double)i{id};"));
                self.loops.push(id);
                self.block(body)?;
                self.loops.pop();
                self.line(&format!("next{id}: ; }} }} after{id}: ;"));
            }
            Stmt::While(condition, body) => {
                let id = self.id();
                self.line("for (;;) {");
                let condition = self.scalar(condition)?;
                self.line(&format!("if (!{condition}) break;"));
                self.loops.push(id);
                self.block(body)?;
                self.loops.pop();
                self.line(&format!("next{id}: ; }} after{id}: ;"));
            }
            Stmt::Whole(slots, line) => {
                let checks: Vec<String> = slots
                    .iter()
                    .map(|slot| format!("(l{slot} == trunc(l{slot})) & (fabs(l{slot}) < INFINITY)"))
                    .collect();
                let failed = self.failed();
                self.line(&format!("if (!({})) {{ c->error = {}; c->line = {line}; {failed}goto out; }}", checks.join(" & "), jit::NOT_WHOLE));
            }
            Stmt::If(condition, then, otherwise) => {
                let condition = self.scalar(condition)?;
                self.line(&format!("if ({condition}) {{"));
                self.block(then)?;
                self.line("} else {");
                self.block(otherwise)?;
                self.line("}");
            }
            Stmt::Break => self.line(&format!("goto after{};", self.loops[self.loops.len() - 1])),
            Stmt::Continue => self.line(&format!("goto next{};", self.loops[self.loops.len() - 1])),
            Stmt::Discard(value) => {
                self.expression(value)?;
            }
            Stmt::Return(value) => {
                for (at, value) in self.expression(value)?.iter().enumerate() {
                    self.line(&format!("r{at} = {value};"));
                }
                self.line("goto out;");
            }
            Stmt::Text(..) => return Err("text".into()),
        }
        Ok(())
    }
}

fn prototype(at: usize, kernel: &Kernel) -> String {
    let mut params = vec!["CTX".to_string()];
    if kernel.loop_vars > 0 {
        params.push("double *restrict p".into());
    }
    params.extend(kernel.flat_params().iter().enumerate().map(|(n, kind)| format!("{} a{n}", ty(*kind))));
    format!("static R{at} k{at}({})", params.join(", "))
}

pub fn source(kernels: &[Kernel]) -> Result<String, String> {
    let mut text = HEAD.to_string();
    for (at, kernel) in kernels.iter().enumerate() {
        text.push_str("typedef struct { ");
        for (n, kind) in kernel.flat_returns().iter().enumerate() {
            let _ = write!(text, "{} r{n}; ", ty(*kind));
        }
        let _ = writeln!(text, "}} R{at};\n{};", prototype(at, kernel));
    }
    for (at, kernel) in kernels.iter().enumerate() {
        let mut emit = Emit { out: String::new(), kernel, kernels, next: 0, loops: Vec::new() };
        emit.line(&format!("{} {{", prototype(at, kernel)));
        for (n, kind) in kernel.flat_returns().iter().enumerate() {
            emit.line(&format!("{} r{n};", ty(*kind)));
        }
        for (slot, kind) in kernel.locals.iter().enumerate() {
            if *kind == Kind::Text {
                return Err("text".into());
            }
            emit.line(&format!("{} l{slot} = 0;", ty(*kind)));
        }
        let offsets = kernel.param_offsets();
        let mut store = String::new();
        for (logical, base) in kernel.param_bases.iter().enumerate() {
            let kind = kernel.signature.params[logical];
            let width = match kind {
                Kind::Struct(index) => kernel.layouts[index as usize].1.len(),
                Kind::List(_) => 3,
                Kind::Closure => 0,
                _ => 1,
            };
            for part in 0..width {
                emit.line(&format!("l{} = a{};", *base as usize + part, offsets[logical] + part));
            }
            if kernel.loop_vars > 0 && matches!(kind, Kind::Num | Kind::Bool | Kind::None) {
                let _ = write!(store, "p[{}] = l{base}; ", offsets[logical]);
            }
        }
        let failed = emit.failed();
        emit.line(&format!("c->depth = c->depth + 1; if ((int32_t)c->depth > {}) {{ c->error = {}; {failed}goto out; }}", jit::MAX_DEPTH, jit::TOO_DEEP));
        emit.block(&kernel.body)?;
        emit.line(&failed);
        emit.line(&format!("out: ; {store}c->depth = c->depth - 1; R{at} r;"));
        for n in 0..kernel.flat_returns().len() {
            emit.line(&format!("r.r{n} = r{n};"));
        }
        emit.line("return r; }");
        text.push_str(&emit.out);

        let mut args = vec!["c".to_string()];
        if kernel.loop_vars > 0 {
            args.push("p".into());
        }
        for (n, kind) in kernel.flat_params().iter().enumerate() {
            args.push(match kind {
                Kind::Num | Kind::None => format!("p[{n}]"),
                Kind::Bool => format!("p[{n}] != 0.0"),
                _ => format!("((char **)p)[{n}]"),
            });
        }
        let _ = writeln!(text, "double e{at}(Ctx *c, double *p, double *o) {{ R{at} r = k{at}({});", args.join(", "));
        for n in 0..kernel.flat_returns().len() {
            let _ = writeln!(text, "o[{n}] = r.r{n};");
        }
        text.push_str("return r.r0; }\n");
    }
    Ok(text)
}

pub fn compile(kernels: &[Kernel], flags: &str) -> Result<Vec<Entry>, String> {
    let text = source(kernels)?;
    let mut hasher = DefaultHasher::new();
    (&text, flags).hash(&mut hasher);
    let dir = std::env::var("KHIPU_CLANG_DIR").map_err(|e| e.to_string())?;
    let stem = format!("{dir}/{:016x}", hasher.finish());
    let library = format!("{stem}.dylib");
    if !std::path::Path::new(&library).exists() {
        std::fs::write(format!("{stem}.c"), &text).map_err(|e| e.to_string())?;
        let status = std::process::Command::new("clang")
            .args(["-ffp-contract=off", "-fno-strict-aliasing", "-fno-strict-float-cast-overflow"])
            .args(["-mcpu=native", "-dynamiclib", "-o", &library, &format!("{stem}.c")])
            .args(flags.split(' '))
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err("clang failed".into());
        }
    }
    let path = CString::new(library).map_err(|e| e.to_string())?;
    // SAFETY: the library was built above from this kernel group, so it exports
    // the three-pointer helper table and one entry per kernel with the signature
    // of `Entry`; it is never closed.
    unsafe {
        let handle = libc::dlopen(path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
        let table = libc::dlsym(handle, c"khipu_helpers".as_ptr()).cast::<*const c_void>();
        if table.is_null() {
            return Err("dlopen failed".into());
        }
        for (at, helper) in jit::helpers().into_iter().enumerate() {
            *table.add(at) = helper.cast();
        }
        Ok((0..kernels.len())
            .map(|at| {
                let name = CString::new(format!("e{at}")).unwrap_or_default();
                std::mem::transmute::<*mut c_void, Entry>(libc::dlsym(handle, name.as_ptr()))
            })
            .collect())
    }
}
