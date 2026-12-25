use std::sync::atomic::{AtomicUsize, Ordering};

use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::{
    AbiParam, Block, BlockArg, FuncRef, InstBuilder, MemFlagsData, Value, types,
};
use cranelift_codegen::isa::CallConv;
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use cranelift_jit::{
    JITBuilder, JITMemoryKind, JITMemoryProvider, JITModule, SystemMemoryProvider,
};
use cranelift_module::{FuncId, Linkage, Module, default_libcall_names};

use crate::kernel::{self, Arith, Cmp, Elem, Expr, Kernel, Kind, Part, Signature, Stmt, offset};
use crate::native::{LEFT, Turns};
use crate::parser::Op;
use crate::task::Wish;
use crate::value::{BIT_LIMIT, BIT_OPS};

pub use crate::native::MAX_DEPTH;

const REMAINDER: i32 = std::mem::offset_of!(Context, remainder) as i32;
const TURNS: i32 = std::mem::offset_of!(Context, turns) as i32;
const LEAVE: i32 = std::mem::offset_of!(Wish, leave) as i32;
const LIMIT: i32 = std::mem::offset_of!(Wish, limit) as i32;
const STOP: i32 = std::mem::offset_of!(Wish, stop) as i32;
const AGAIN: i32 = std::mem::offset_of!(Turns, again) as i32;
const NEXT: i32 = std::mem::offset_of!(Turns, next) as i32;
const END: i32 = std::mem::offset_of!(Turns, end) as i32;
const PIECE: i64 = 4_096;
const LARGEST_FRAME: u32 = crate::STACK_SIZE as u32 / 2 / MAX_DEPTH;

#[repr(C)]
#[derive(Default)]
pub struct Context {
    pub depth: u32,
    pub error: u32,
    pub line: u32,
    pub wrote: u32,
    pub index: f64,
    pub length: f64,
    pub globals: usize,
    pub remainder: f64,
    pub turns: usize,
}

pub const TOO_DEEP: u32 = 1;
pub const NOT_WHOLE: u32 = 2;
pub const OUT_OF_RANGE: u32 = 3;
pub const BROKEN_CONTRACT: u32 = 4;
pub const STOPPED: u32 = 5;
pub const BITS: u32 = 6;

pub type Entry = unsafe extern "C" fn(*mut Context, *mut f64, *mut f64) -> f64;

pub struct Compiled {
    pub entry: Entry,
    pub signature: Signature,
}

extern "C" fn pause() {
    crate::task::pause();
}

extern "C" fn remainder(x: f64, y: f64) -> f64 {
    x % y
}

fn grow<T>(list: *mut Vec<T>, value: T) -> *mut T {
    // SAFETY: `list` is the handle `native::arguments` took from a `List`
    // it holds borrowed mutably for the whole kernel call, so it points at a
    // live `Vec<T>` that nothing else reads or writes until the call returns.
    let list = unsafe { &mut *list };
    list.push(value);
    list.as_mut_ptr()
}

extern "C" fn push_number(list: *mut Vec<f64>, value: f64) -> *mut f64 {
    grow(list, value)
}

extern "C" fn push_bool(list: *mut Vec<bool>, value: u64) -> *mut bool {
    grow(list, value != 0)
}

fn text<'a>(text: *mut String) -> &'a mut String {
    // SAFETY: `text` came from `text_new` in this kernel call and is freed only
    // by `text_free` at the kernel's exit, after every other use of it.
    unsafe { &mut *text }
}

fn literal(literal: *const String) -> &'static str {
    // SAFETY: `literal` points at a string `compile` leaked, so it lives for the
    // rest of the program and is never written.
    unsafe { (*literal).as_str() }
}

extern "C" fn text_new() -> *mut String {
    Box::into_raw(Box::new(String::with_capacity(32)))
}

extern "C" fn text_free(text: *mut String) {
    // SAFETY: `text` came from `text_new` and is freed once, at the kernel's exit.
    drop(unsafe { Box::from_raw(text) });
}

extern "C" fn text_start(target: *mut String, first: *const String) {
    let target = text(target);
    target.clear();
    target.push_str(literal(first));
}

extern "C" fn text_push(target: *mut String, more: *const String) {
    text(target).push_str(literal(more));
}

extern "C" fn text_number(target: *mut String, value: f64) -> f64 {
    let target = text(target);
    let before = target.len();
    let _ = crate::value::write_number(target, value);
    (target.len() - before) as f64
}

#[derive(Clone, Copy)]
struct Texts<T> {
    new: T,
    free: T,
    start: T,
    push: T,
    number: T,
}

impl<T> Texts<T> {
    fn map<U>(self, mut f: impl FnMut(T) -> U) -> Texts<U> {
        Texts {
            new: f(self.new),
            free: f(self.free),
            start: f(self.start),
            push: f(self.push),
            number: f(self.number),
        }
    }
}

fn declare_texts(module: &mut JITModule) -> Result<Texts<FuncId>, String> {
    let helpers: [(&str, *const u8, &[types::Type], &[types::Type]); 5] = [
        ("khipu_text_new", text_new as *const u8, &[], &[types::I64]),
        (
            "khipu_text_free",
            text_free as *const u8,
            &[types::I64],
            &[],
        ),
        (
            "khipu_text_start",
            text_start as *const u8,
            &[types::I64, types::I64],
            &[],
        ),
        (
            "khipu_text_push",
            text_push as *const u8,
            &[types::I64, types::I64],
            &[],
        ),
        (
            "khipu_text_number",
            text_number as *const u8,
            &[types::I64, types::F64],
            &[types::F64],
        ),
    ];
    let mut ids = Vec::with_capacity(helpers.len());
    for (name, _, params, returns) in helpers {
        let mut signature = module.make_signature();
        signature
            .params
            .extend(params.iter().map(|ty| AbiParam::new(*ty)));
        signature
            .returns
            .extend(returns.iter().map(|ty| AbiParam::new(*ty)));
        ids.push(
            module
                .declare_function(name, Linkage::Import, &signature)
                .map_err(|e| e.to_string())?,
        );
    }
    Ok(Texts {
        new: ids[0],
        free: ids[1],
        start: ids[2],
        push: ids[3],
        number: ids[4],
    })
}

fn block_args(values: &[Value]) -> Vec<BlockArg> {
    values.iter().copied().map(BlockArg::from).collect()
}

fn ty(kind: Kind) -> types::Type {
    match kind {
        Kind::Num | Kind::None => types::F64,
        Kind::Bool => types::I8,
        Kind::Struct(_) => unreachable!("struct values are passed as their fields"),
        Kind::Closure => unreachable!("a closure takes no value in a kernel"),
        Kind::List(_) | Kind::Text => types::I64,
    }
}

fn size(elem: Elem) -> (types::Type, i64) {
    match elem {
        Elem::Num => (types::F64, 8),
        Elem::Bool => (types::I8, 1),
        Elem::List => (types::I64, 16),
        Elem::Struct(_) => unreachable!("an item of a list of structs is read by its fields"),
    }
}

fn signature(module: &JITModule, kernel: &Kernel) -> cranelift_codegen::ir::Signature {
    let mut signature = module.make_signature();
    signature.params.push(AbiParam::new(types::I64));
    if kernel.loop_vars > 0 {
        signature.params.push(AbiParam::new(types::I64));
    }
    for kind in kernel.flat_params() {
        signature.params.push(AbiParam::new(ty(kind)));
    }
    for kind in kernel.flat_returns() {
        signature.returns.push(AbiParam::new(ty(kind)));
    }
    signature
}

static GROUPS: AtomicUsize = AtomicUsize::new(0);

pub fn compile(kernels: &[Kernel]) -> Result<Vec<Compiled>, String> {
    let mut flags = settings::builder();
    flags.set("opt_level", "speed").map_err(|e| e.to_string())?;
    flags.set("is_pic", "false").map_err(|e| e.to_string())?;
    let isa = cranelift_native::builder()
        .map_err(std::string::ToString::to_string)?
        .finish(settings::Flags::new(flags))
        .map_err(|e| e.to_string())?;
    let mut builder = JITBuilder::with_isa(isa, default_libcall_names());
    let mut memory = SystemMemoryProvider::new();
    let group = GROUPS.fetch_add(1, Ordering::Relaxed);
    let skipped = group * 448 % 3072 + group / 48 % 4 * 4096;
    memory
        .allocate(skipped, 64, JITMemoryKind::Executable)
        .map_err(|e| e.to_string())?;
    builder.memory_provider(Box::new(memory));
    builder.symbol("khipu_remainder", remainder as *const u8);
    builder.symbol("khipu_pause", pause as *const u8);
    builder.symbol("khipu_push_number", push_number as *const u8);
    builder.symbol("khipu_push_bool", push_bool as *const u8);
    builder.symbol("khipu_text_new", text_new as *const u8);
    builder.symbol("khipu_text_free", text_free as *const u8);
    builder.symbol("khipu_text_start", text_start as *const u8);
    builder.symbol("khipu_text_push", text_push as *const u8);
    builder.symbol("khipu_text_number", text_number as *const u8);
    let mut module = JITModule::new(builder);
    let texts = declare_texts(&mut module)?;

    let mut push_signature = module.make_signature();
    push_signature.params.push(AbiParam::new(types::I64));
    push_signature.params.push(AbiParam::new(types::F64));
    push_signature.returns.push(AbiParam::new(types::I64));
    let push_number_id = module
        .declare_function("khipu_push_number", Linkage::Import, &push_signature)
        .map_err(|e| e.to_string())?;
    push_signature.params[1] = AbiParam::new(types::I64);
    let push_bool_id = module
        .declare_function("khipu_push_bool", Linkage::Import, &push_signature)
        .map_err(|e| e.to_string())?;

    let mut remainder_signature = module.make_signature();
    remainder_signature.params.push(AbiParam::new(types::F64));
    remainder_signature.params.push(AbiParam::new(types::F64));
    remainder_signature.returns.push(AbiParam::new(types::F64));
    let remainder_id = module
        .declare_function("khipu_remainder", Linkage::Import, &remainder_signature)
        .map_err(|e| e.to_string())?;

    let mut functions = FunctionBuilderContext::new();
    let remainder_id = define_remainder(&mut module, &mut functions, remainder_id)?;
    let pause_id = match crate::task::wish() {
        Some(wish) => Some((define_pause(&mut module, &mut functions)?, wish)),
        None => None,
    };

    let mut ids = Vec::with_capacity(kernels.len());
    for (index, kernel) in kernels.iter().enumerate() {
        let sig = signature(&module, kernel);
        let id = module
            .declare_function(&format!("k{index}"), Linkage::Local, &sig)
            .map_err(|e| e.to_string())?;
        ids.push(id);
    }
    let mut entries = Vec::with_capacity(kernels.len());
    for index in 0..kernels.len() {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(types::I64));
        sig.params.push(AbiParam::new(types::I64));
        sig.params.push(AbiParam::new(types::I64));
        sig.returns.push(AbiParam::new(types::F64));
        let id = module
            .declare_function(&format!("e{index}"), Linkage::Local, &sig)
            .map_err(|e| e.to_string())?;
        entries.push(id);
    }

    for (index, kernel) in kernels.iter().enumerate() {
        define_kernel(
            &mut module,
            &mut functions,
            kernels,
            index,
            &ids,
            ([remainder_id, push_number_id, push_bool_id], pause_id),
            texts,
        )?;
        define_entry(
            &mut module,
            &mut functions,
            kernel,
            entries[index],
            ids[index],
        )?;
    }
    module.finalize_definitions().map_err(|e| e.to_string())?;

    let compiled = kernels
        .iter()
        .zip(&entries)
        .map(|(kernel, id)| {
            let pointer = module.get_finalized_function(*id);
            // SAFETY: `e{index}` was declared and defined above with exactly the
            // signature `Entry` describes: (i64 context pointer, i64 argument
            // pointer, i64 result pointer) -> f64. The module is leaked below, so the code stays
            // mapped for the rest of the program.
            let entry: Entry = unsafe { std::mem::transmute::<*const u8, Entry>(pointer) };
            Compiled {
                entry,
                signature: kernel.signature.clone(),
            }
        })
        .collect();
    Box::leak(Box::new(module));
    Ok(compiled)
}

fn define_remainder(
    module: &mut JITModule,
    functions: &mut FunctionBuilderContext,
    target: FuncId,
) -> Result<FuncId, String> {
    let mut context = module.make_context();
    let signature = &mut context.func.signature;
    signature.call_conv = CallConv::PreserveAll;
    signature
        .params
        .extend([types::I64, types::F64, types::F64].map(AbiParam::new));
    let id = module
        .declare_function("remainder", Linkage::Local, signature)
        .map_err(|e| e.to_string())?;
    let callee = module.declare_func_in_func(target, &mut context.func);
    let mut b = FunctionBuilder::new(&mut context.func, functions);
    let block = b.create_block();
    b.append_block_params_for_function_params(block);
    b.switch_to_block(block);
    b.seal_block(block);
    let params = b.block_params(block).to_vec();
    let call = b.ins().call(callee, &params[1..]);
    let exact = b.inst_results(call)[0];
    b.ins()
        .store(MemFlagsData::trusted(), exact, params[0], REMAINDER);
    b.ins().return_(&[]);
    b.finalize(module.target_config());
    module
        .define_function(id, &mut context)
        .map_err(|e| e.to_string())?;
    module.clear_context(&mut context);
    Ok(id)
}

fn define_pause(
    module: &mut JITModule,
    functions: &mut FunctionBuilderContext,
) -> Result<FuncId, String> {
    let signature = module.make_signature();
    let target = module
        .declare_function("khipu_pause", Linkage::Import, &signature)
        .map_err(|e| e.to_string())?;
    let mut context = module.make_context();
    context.func.signature.call_conv = CallConv::PreserveAll;
    let id = module
        .declare_function("pause", Linkage::Local, &context.func.signature)
        .map_err(|e| e.to_string())?;
    let callee = module.declare_func_in_func(target, &mut context.func);
    let mut b = FunctionBuilder::new(&mut context.func, functions);
    let block = b.create_block();
    b.switch_to_block(block);
    b.seal_block(block);
    b.ins().call(callee, &[]);
    b.ins().return_(&[]);
    b.finalize(module.target_config());
    module
        .define_function(id, &mut context)
        .map_err(|e| e.to_string())?;
    module.clear_context(&mut context);
    Ok(id)
}

fn define_entry(
    module: &mut JITModule,
    functions: &mut FunctionBuilderContext,
    kernel: &Kernel,
    id: FuncId,
    target: FuncId,
) -> Result<(), String> {
    let mut context = module.make_context();
    context
        .func
        .signature
        .params
        .push(AbiParam::new(types::I64));
    context
        .func
        .signature
        .params
        .push(AbiParam::new(types::I64));
    context
        .func
        .signature
        .params
        .push(AbiParam::new(types::I64));
    context
        .func
        .signature
        .returns
        .push(AbiParam::new(types::F64));
    let callee = module.declare_func_in_func(target, &mut context.func);
    let mut b = FunctionBuilder::new(&mut context.func, functions);
    let block = b.create_block();
    b.append_block_params_for_function_params(block);
    b.switch_to_block(block);
    b.seal_block(block);
    let params = b.block_params(block).to_vec();
    let state = params[0];
    let pointer = params[1];
    let out = params[2];
    let mut args = vec![state];
    if kernel.loop_vars > 0 {
        args.push(pointer);
    }
    for (at, kind) in kernel.flat_params().into_iter().enumerate() {
        let raw = b
            .ins()
            .load(types::F64, MemFlagsData::trusted(), pointer, 8 * at as i32);
        args.push(match kind {
            Kind::Num | Kind::None => raw,
            Kind::Bool => {
                let zero = b.ins().f64const(0.0);
                b.ins().fcmp(FloatCC::NotEqual, raw, zero)
            }
            Kind::Struct(_) | Kind::Closure | Kind::Text => {
                unreachable!("struct params are flattened")
            }
            Kind::List(_) => {
                let mut flags = MemFlagsData::new();
                flags.set_endianness(cranelift_codegen::ir::Endianness::Little);
                b.ins().bitcast(types::I64, flags, raw)
            }
        });
    }
    let call = b.ins().call(callee, &args);
    let results = b.inst_results(call).to_vec();
    let mut first = b.ins().f64const(0.0);
    for (at, value) in results.iter().enumerate() {
        let raw = match kernel.flat_returns()[at] {
            Kind::Num | Kind::None => *value,
            Kind::Bool => {
                let wide = b.ins().uextend(types::I32, *value);
                b.ins().fcvt_from_uint(types::F64, wide)
            }
            Kind::Struct(_) => unreachable!("struct returns are flattened"),
            Kind::List(_) | Kind::Closure | Kind::Text => unreachable!("only values are returned"),
        };
        if at == 0 {
            first = raw;
        }
        b.ins()
            .store(MemFlagsData::trusted(), raw, out, 8 * at as i32);
    }
    b.ins().return_(&[first]);
    b.finalize(module.target_config());
    module
        .define_function(id, &mut context)
        .map_err(|e| e.to_string())?;
    module.clear_context(&mut context);
    Ok(())
}

struct Lowering<'a, 'b> {
    b: FunctionBuilder<'b>,
    kernels: &'a [Kernel],
    kernel: &'a Kernel,
    state: Value,
    deeper: Value,
    inlined: u32,
    held: Vec<Variable>,
    locals: Vec<Variable>,
    exit: Block,
    propagate: Block,
    loops: Vec<(Block, Block)>,
    turn: Option<(u32, Variable)>,
    callees: Vec<FuncRef>,
    remainder: FuncRef,
    pause: Option<(FuncRef, &'static Wish)>,
    push: [FuncRef; 2],
    texts: Texts<FuncRef>,
    terminated: bool,
}

fn bind(
    b: &mut FunctionBuilder,
    kernel: &Kernel,
    params: &[Value],
    texts: Texts<FuncRef>,
) -> Vec<Variable> {
    let mut locals = Vec::with_capacity(kernel.locals.len());
    for kind in &kernel.locals {
        let variable = b.declare_var(ty(*kind));
        let initial = match kind {
            Kind::Num | Kind::None => b.ins().f64const(0.0),
            Kind::Bool => b.ins().iconst(types::I8, 0),
            Kind::Struct(_) | Kind::Closure => unreachable!("never a local"),
            Kind::List(_) => b.ins().iconst(types::I64, 0),
            Kind::Text => {
                let call = b.ins().call(texts.new, &[]);
                b.inst_results(call)[0]
            }
        };
        b.def_var(variable, initial);
        locals.push(variable);
    }
    let offsets = kernel.param_offsets();
    for (logical, base) in kernel.param_bases.iter().enumerate() {
        let parts = match kernel.signature.params[logical] {
            Kind::Struct(index) => kernel.layouts[index as usize].1.len(),
            Kind::List(_) => 3,
            Kind::Closure => 0,
            _ => 1,
        };
        for part in 0..parts {
            b.def_var(
                locals[*base as usize + part],
                params[offsets[logical] + part],
            );
        }
    }
    locals
}

fn define_kernel(
    module: &mut JITModule,
    functions: &mut FunctionBuilderContext,
    kernels: &[Kernel],
    index: usize,
    ids: &[FuncId],
    (helpers, pause): ([FuncId; 3], Option<(FuncId, &'static Wish)>),
    texts: Texts<FuncId>,
) -> Result<(), String> {
    let kernel = &kernels[index];
    let mut context = module.make_context();
    context.func.signature = signature(module, kernel);
    let callees: Vec<FuncRef> = ids
        .iter()
        .map(|callee| module.declare_func_in_func(*callee, &mut context.func))
        .collect();
    let [remainder, push_number, push_bool] =
        helpers.map(|helper| module.declare_func_in_func(helper, &mut context.func));
    let pause =
        pause.map(|(helper, wish)| (module.declare_func_in_func(helper, &mut context.func), wish));
    let texts = texts.map(|helper| module.declare_func_in_func(helper, &mut context.func));
    let mut b = FunctionBuilder::new(&mut context.func, functions);

    let entry = b.create_block();
    let body = b.create_block();
    let overflow = b.create_block();
    let propagate = b.create_block();
    let exit = b.create_block();
    b.append_block_params_for_function_params(entry);
    let returns = kernel.flat_returns();
    for kind in &returns {
        b.append_block_param(propagate, ty(*kind));
        b.append_block_param(exit, ty(*kind));
    }

    b.switch_to_block(entry);
    b.seal_block(entry);
    let params: Vec<Value> = b.block_params(entry).to_vec();
    let state = params[0];
    let pointer = (kernel.loop_vars > 0).then(|| params[1]);
    let shift = 1 + usize::from(pointer.is_some());
    let offsets = kernel.param_offsets();
    let locals = bind(&mut b, kernel, &params[shift..], texts);
    let depth = b.ins().load(types::I32, MemFlagsData::trusted(), state, 0);
    let deeper = b.ins().iadd_imm_s(depth, 1);
    b.ins().store(MemFlagsData::trusted(), deeper, state, 0);
    let mut held = Vec::new();
    if kernel.stays && kernel.loop_vars > 0 && !kernel.globals.is_empty() {
        let globals = b.ins().load(types::I64, MemFlagsData::trusted(), state, 32);
        for at in 0..kernel.globals.len() as i32 {
            let value = b
                .ins()
                .load(types::F64, MemFlagsData::trusted(), globals, 8 * at);
            held.push(b.declare_var(types::F64));
            b.def_var(held[at as usize], value);
        }
    }
    let too_deep = |b: &mut FunctionBuilder| {
        b.ins()
            .icmp_imm_s(IntCC::SignedGreaterThan, deeper, i64::from(MAX_DEPTH))
    };
    match pause {
        Some((pause, wish)) => {
            let asked = b.create_block();
            let paused = b.create_block();
            b.set_cold_block(asked);
            b.set_cold_block(paused);
            let limit = watched(&mut b, wish, LIMIT);
            let past = b.ins().icmp(IntCC::SignedGreaterThan, deeper, limit);
            b.ins().brif(past, asked, &[], body, &[]);
            b.switch_to_block(asked);
            b.seal_block(asked);
            let too_deep = too_deep(&mut b);
            b.ins().brif(too_deep, overflow, &[], paused, &[]);
            b.switch_to_block(paused);
            b.seal_block(paused);
            b.ins().call(pause, &[]);
            let stopped = b.create_block();
            let stop = watched(&mut b, wish, STOP);
            b.ins().brif(stop, stopped, &[], body, &[]);
            b.switch_to_block(stopped);
            b.seal_block(stopped);
            let code = b.ins().iconst(types::I32, i64::from(STOPPED));
            b.ins().store(MemFlagsData::trusted(), code, state, 4);
            let failed = failure_values(&mut b, &returns);
            b.ins().jump(propagate, &block_args(&failed));
        }
        None => {
            let too_deep = too_deep(&mut b);
            b.ins().brif(too_deep, overflow, &[], body, &[]);
        }
    }

    b.switch_to_block(overflow);
    b.seal_block(overflow);
    let one = b.ins().iconst(types::I32, 1);
    b.ins().store(MemFlagsData::trusted(), one, state, 4);
    let failed = failure_values(&mut b, &returns);
    b.ins().jump(propagate, &block_args(&failed));

    b.switch_to_block(body);
    b.seal_block(body);

    let mut lowering = Lowering {
        b,
        kernels,
        kernel,
        state,
        deeper,
        inlined: 0,
        held,
        locals,
        exit,
        propagate,
        loops: Vec::new(),
        turn: None,
        callees,
        remainder,
        pause,
        push: [push_number, push_bool],
        texts,
        terminated: false,
    };
    lowering.block(&kernel.body);
    if !lowering.terminated {
        let failed = failure_values(&mut lowering.b, &returns);
        lowering.b.ins().jump(exit, &block_args(&failed));
    }

    lowering.b.switch_to_block(propagate);
    lowering.b.seal_block(propagate);
    let carried = lowering.b.block_params(propagate).to_vec();
    lowering.b.ins().jump(exit, &block_args(&carried));

    lowering.b.switch_to_block(exit);
    lowering.b.seal_block(exit);
    let result = lowering.b.block_params(exit).to_vec();
    for (slot, kind) in kernel.locals.iter().enumerate() {
        if *kind == Kind::Text {
            let text = lowering.b.use_var(lowering.locals[slot]);
            lowering.b.ins().call(texts.free, &[text]);
        }
    }
    if kernel.writes_globals && !lowering.held.is_empty() {
        let globals = lowering.globals();
        for (at, held) in lowering.held.iter().enumerate() {
            let value = lowering.b.use_var(*held);
            lowering
                .b
                .ins()
                .store(MemFlagsData::trusted(), value, globals, 8 * at as i32);
        }
    }
    if let Some(pointer) = pointer {
        for (logical, base) in kernel.param_bases.iter().enumerate() {
            let kind = kernel.signature.params[logical];
            if !matches!(kind, Kind::Num | Kind::Bool | Kind::None) {
                continue;
            }
            let value = lowering.b.use_var(lowering.locals[*base as usize]);
            let raw = match kind {
                Kind::Bool => {
                    let wide = lowering.b.ins().uextend(types::I32, value);
                    lowering.b.ins().fcvt_from_uint(types::F64, wide)
                }
                _ => value,
            };
            lowering.b.ins().store(
                MemFlagsData::trusted(),
                raw,
                pointer,
                8 * offsets[logical] as i32,
            );
        }
    }
    let depth = lowering
        .b
        .ins()
        .load(types::I32, MemFlagsData::trusted(), state, 0);
    let shallower = lowering.b.ins().iadd_imm_s(depth, -1);
    lowering
        .b
        .ins()
        .store(MemFlagsData::trusted(), shallower, state, 0);
    lowering.b.ins().return_(&result);
    lowering.b.finalize(module.target_config());

    module
        .define_function(ids[index], &mut context)
        .map_err(|e| format!("{e:?}"))?;
    let layout = context
        .compiled_code()
        .and_then(|code| code.buffer.frame_layout());
    if layout.is_some_and(|layout| layout.frame_to_fp_offset > LARGEST_FRAME) {
        return Err("frame-too-large".to_string());
    }
    module.clear_context(&mut context);
    Ok(())
}

fn watched(b: &mut FunctionBuilder, wish: &'static Wish, offset: i32) -> Value {
    let wish = b.ins().iconst(types::I64, std::ptr::from_ref(wish) as i64);
    let flags = MemFlagsData::trusted().with_volatile(true);
    b.ins().load(types::I32, flags, wish, offset)
}

fn failure_values(b: &mut FunctionBuilder, kinds: &[Kind]) -> Vec<Value> {
    kinds
        .iter()
        .map(|kind| match *kind {
            Kind::Num | Kind::None => b.ins().f64const(f64::NAN),
            Kind::Bool => b.ins().iconst(types::I8, 0),
            Kind::Struct(_) => unreachable!("struct returns are flattened"),
            Kind::List(_) | Kind::Closure | Kind::Text => unreachable!("only values are returned"),
        })
        .collect()
}

impl<'a> Lowering<'a, '_> {
    fn turns(&mut self) -> Value {
        self.b
            .ins()
            .load(types::I64, MemFlagsData::trusted(), self.state, TURNS)
    }

    fn exact(&mut self, next: Value, otherwise: Block) -> Value {
        if self.b.func.dfg.value_type(next) == types::F64 {
            return next;
        }
        let float = self.b.ins().fcvt_from_sint(types::F64, next);
        let back = self.b.ins().fcvt_to_sint_sat(types::I64, float);
        let same = self.b.ins().icmp(IntCC::Equal, back, next);
        let fits = self.b.create_block();
        self.b.set_cold_block(fits);
        self.b.ins().brif(same, fits, &[], otherwise, &[]);
        self.b.switch_to_block(fits);
        self.b.seal_block(fits);
        float
    }

    fn in_pieces(&self, body: &[Stmt]) -> bool {
        self.pause.is_some() && self.callees.len() == 1 && kernel::one_level(body, true)
    }

    fn next_piece(&mut self, more: Value, after: Block, next: (Value, Value)) {
        let ask = self.b.create_block();
        let refill = self.b.create_block();
        self.b.ins().brif(more, ask, &[], after, &[]);
        self.b.switch_to_block(ask);
        self.b.seal_block(ask);
        self.next_turn(refill, Some(next));
        self.b.switch_to_block(refill);
        self.b.seal_block(refill);
    }

    fn next_turn(&mut self, header: Block, next: Option<(Value, Value)>) {
        let Some((pause, wish)) = self.pause else {
            self.b.ins().jump(header, &[]);
            return;
        };
        let asked = self.b.create_block();
        self.b.set_cold_block(asked);
        let leaves =
            self.kernel.loop_vars > 0 && self.loops.is_empty() && self.kernel.enters_cheaply();
        if !leaves {
            let limit = watched(&mut self.b, wish, LIMIT);
            self.b.ins().brif(limit, header, &[], asked, &[]);
            self.b.switch_to_block(asked);
            self.b.seal_block(asked);
            self.b.ins().call(pause, &[]);
            let stopped = self.b.create_block();
            let stop = watched(&mut self.b, wish, STOP);
            self.b.ins().brif(stop, stopped, &[], header, &[]);
            self.b.switch_to_block(stopped);
            self.b.seal_block(stopped);
            self.fault(STOPPED, 0);
            let failed = failure_values(&mut self.b, &self.kernel.flat_returns());
            self.b.ins().jump(self.propagate, &block_args(&failed));
            return;
        }
        let leave = watched(&mut self.b, wish, LEAVE);
        self.b.ins().brif(leave, asked, &[], header, &[]);
        self.b.switch_to_block(asked);
        self.b.seal_block(asked);
        let next = next.map(|(next, end)| (self.exact(next, header), end));
        if let Some((next, end)) = next {
            let turns = self.turns();
            let one = self.b.ins().iconst(types::I64, 1);
            for (value, offset) in [(next, NEXT), (end, END), (one, AGAIN)] {
                self.b
                    .ins()
                    .store(MemFlagsData::trusted(), value, turns, offset);
            }
        }
        let left = self.b.ins().f64const(LEFT);
        self.b.ins().jump(self.exit, &block_args(&[left]));
    }

    fn block(&mut self, block: &[Stmt]) {
        for stmt in block {
            if self.terminated {
                return;
            }
            self.statement(stmt);
        }
    }

    fn scalar(&mut self, expr: &Expr) -> Value {
        self.expression(expr)
            .into_iter()
            .next()
            .expect("a scalar expression")
    }

    fn assign(&mut self, slot: u32, expr: &Expr) {
        let values = self.expression(expr);
        if self.kernel.struct_fields(slot).is_some()
            || matches!(self.kernel.locals[slot as usize], Kind::List(_))
        {
            for (at, value) in values.into_iter().enumerate() {
                self.b.def_var(self.locals[slot as usize + at], value);
            }
        } else {
            self.b.def_var(self.locals[slot as usize], values[0]);
        }
    }

    fn statement(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Set(slot, value) => self.assign(*slot, value),
            Stmt::SetGlobal(at, value) => {
                let value = self.scalar(value);
                let raw = match self.kernel.globals[*at as usize].1 {
                    Kind::Bool => {
                        let wide = self.b.ins().uextend(types::I32, value);
                        self.b.ins().fcvt_from_uint(types::F64, wide)
                    }
                    _ => value,
                };
                if let Some(held) = self.held.get(*at as usize) {
                    self.b.def_var(*held, raw);
                } else {
                    let globals = self.globals();
                    self.b
                        .ins()
                        .store(MemFlagsData::trusted(), raw, globals, 8 * *at as i32);
                }
            }
            Stmt::MakeStruct(base, fields) => {
                for (at, field) in fields.iter().enumerate() {
                    let value = self.scalar(field);
                    self.b.def_var(self.locals[*base as usize + at], value);
                }
            }
            Stmt::SetField(base, offset, value) => {
                let value = self.scalar(value);
                self.b
                    .def_var(self.locals[*base as usize + *offset as usize], value);
            }
            Stmt::SetIndexList(base, elem, index, value, line) => {
                let index = self.index(index, *line);
                let value = self.scalar(value);
                let address = self.list_address(*base, *elem, index, *line);
                self.b
                    .ins()
                    .store(MemFlagsData::trusted(), value, address, 0);
                self.wrote();
            }
            Stmt::SetItemField(list, index, offset, value, line) => {
                let index = self.index(index, *line);
                let (address, kind) = self.item_address(*list, index, *offset, *line);
                let value = self.scalar(value);
                let raw = match kind {
                    Kind::Bool => {
                        let wide = self.b.ins().uextend(types::I32, value);
                        self.b.ins().fcvt_from_uint(types::F64, wide)
                    }
                    _ => value,
                };
                self.b.ins().store(MemFlagsData::trusted(), raw, address, 0);
                self.wrote();
            }
            Stmt::Push(base, elem, value) => {
                let value = self.scalar(value);
                let (helper, value) = match elem {
                    Elem::Num => (self.push[0], value),
                    Elem::Bool => (self.push[1], self.b.ins().uextend(types::I64, value)),
                    Elem::List | Elem::Struct(_) => {
                        unreachable!("a list of lists or structs is never pushed onto")
                    }
                };
                let handle = self.b.use_var(self.locals[*base as usize]);
                let call = self.b.ins().call(helper, &[handle, value]);
                let data = self.b.inst_results(call)[0];
                self.b.def_var(self.locals[*base as usize + 1], data);
                let len = self.b.use_var(self.locals[*base as usize + 2]);
                let one = self.b.ins().f64const(1.0);
                let longer = self.b.ins().fadd(len, one);
                self.b.def_var(self.locals[*base as usize + 2], longer);
                self.wrote();
            }
            Stmt::ForList {
                list,
                elem,
                counter,
                var,
                body,
            } => {
                let header = self.b.create_block();
                let inner = self.b.create_block();
                let latch = self.b.create_block();
                let after = self.b.create_block();
                let piece = self.in_pieces(body).then(|| {
                    let start = self.b.use_var(self.locals[*counter as usize]);
                    let stop = self.b.declare_var(types::F64);
                    self.b.def_var(stop, start);
                    (stop, self.b.create_block())
                });
                self.b.ins().jump(header, &[]);
                self.b.switch_to_block(header);
                let current = self.b.use_var(self.locals[*counter as usize]);
                let len = self.b.use_var(self.locals[*list as usize + 2]);
                let (bound, done) = match piece {
                    Some((stop, piece)) => (self.b.use_var(stop), piece),
                    None => (len, after),
                };
                let more = self.b.ins().fcmp(FloatCC::LessThan, current, bound);
                self.b.ins().brif(more, inner, &[], done, &[]);
                self.b.switch_to_block(inner);
                self.b.seal_block(inner);
                if !matches!(elem, Elem::Struct(_)) {
                    let current = self.b.use_var(self.locals[*counter as usize]);
                    let (load, width) = size(*elem);
                    let whole = self.b.ins().fcvt_to_sint_sat(types::I64, current);
                    let bytes = self.b.ins().imul_imm_s(whole, width);
                    let data = self.b.use_var(self.locals[*list as usize + 1]);
                    let address = self.b.ins().iadd(data, bytes);
                    let item = self.b.ins().load(load, MemFlagsData::trusted(), address, 0);
                    self.b.def_var(self.locals[*var as usize], item);
                }
                self.loops.push((latch, after));
                self.terminated = false;
                self.block(body);
                if !self.terminated {
                    self.b.ins().jump(latch, &[]);
                }
                self.loops.pop();
                self.b.switch_to_block(latch);
                self.b.seal_block(latch);
                let current = self.b.use_var(self.locals[*counter as usize]);
                let one = self.b.ins().f64const(1.0);
                let next = self.b.ins().fadd(current, one);
                self.b.def_var(self.locals[*counter as usize], next);
                if let Some((stop, piece)) = piece {
                    self.b.ins().jump(header, &[]);
                    self.b.switch_to_block(piece);
                    self.b.seal_block(piece);
                    let current = self.b.use_var(self.locals[*counter as usize]);
                    let len = self.b.use_var(self.locals[*list as usize + 2]);
                    let more = self.b.ins().fcmp(FloatCC::LessThan, current, len);
                    self.next_piece(more, after, (current, current));
                    let most = self.b.ins().f64const(PIECE as f64);
                    let far = self.b.ins().fadd(current, most);
                    let near = self.b.ins().fmin(far, len);
                    self.b.def_var(stop, near);
                    self.b.ins().jump(header, &[]);
                } else {
                    self.next_turn(header, Some((next, next)));
                }
                self.b.seal_block(header);
                self.b.switch_to_block(after);
                self.b.seal_block(after);
                self.terminated = false;
            }
            Stmt::Discard(value) => {
                self.expression(value);
            }
            Stmt::Text(slot, parts) => {
                let target = self.b.use_var(self.locals[*slot as usize]);
                let (first, rest) = match parts.split_first() {
                    Some((Part::Literal(first), rest)) => (first.as_str(), rest),
                    _ => ("", &parts[..]),
                };
                let mut count = self.b.ins().f64const(first.chars().count() as f64);
                let first = self.literal(first);
                self.b.ins().call(self.texts.start, &[target, first]);
                for part in rest {
                    let added = match part {
                        Part::Literal(more) => {
                            let chars = self.b.ins().f64const(more.chars().count() as f64);
                            let more = self.literal(more);
                            self.b.ins().call(self.texts.push, &[target, more]);
                            chars
                        }
                        Part::Number(value) => {
                            let value = self.scalar(value);
                            let call = self.b.ins().call(self.texts.number, &[target, value]);
                            self.b.inst_results(call)[0]
                        }
                    };
                    count = self.b.ins().fadd(count, added);
                }
                self.b.def_var(self.locals[*slot as usize + 1], count);
            }
            Stmt::Return(value) => {
                let values = self.expression(value);
                self.b.ins().jump(self.exit, &block_args(&values));
                self.terminated = true;
            }
            Stmt::If(condition, then, otherwise) => {
                let then_block = self.b.create_block();
                let else_block = self.b.create_block();
                let merge = self.b.create_block();
                self.branch(condition, then_block, else_block);
                let mut merged = false;
                for (block, body) in [(then_block, then), (else_block, otherwise)] {
                    self.b.switch_to_block(block);
                    self.b.seal_block(block);
                    self.terminated = false;
                    self.block(body);
                    if !self.terminated {
                        self.b.ins().jump(merge, &[]);
                        merged = true;
                    }
                }
                self.b.switch_to_block(merge);
                self.b.seal_block(merge);
                self.terminated = !merged;
                if !merged {
                    let failed = failure_values(&mut self.b, &self.kernel.flat_returns());
                    self.b.ins().jump(self.exit, &block_args(&failed));
                }
            }
            Stmt::While(condition, body) => {
                let header = self.b.create_block();
                let inner = self.b.create_block();
                let after = self.b.create_block();
                self.b.ins().jump(header, &[]);
                self.b.switch_to_block(header);
                self.branch(condition, inner, after);
                self.b.switch_to_block(inner);
                self.b.seal_block(inner);
                let latch = match self.pause {
                    Some(_) => self.b.create_block(),
                    None => header,
                };
                self.loops.push((latch, after));
                self.terminated = false;
                self.turn = None;
                self.block(body);
                if !self.terminated {
                    self.b.ins().jump(latch, &[]);
                }
                self.loops.pop();
                if latch != header {
                    self.b.switch_to_block(latch);
                    self.b.seal_block(latch);
                    self.next_turn(header, None);
                }
                self.b.seal_block(header);
                self.b.switch_to_block(after);
                self.b.seal_block(after);
                self.terminated = false;
            }
            Stmt::BrokenContract => {
                self.fault(BROKEN_CONTRACT, 0);
                let failed = failure_values(&mut self.b, &self.kernel.flat_returns());
                self.b.ins().jump(self.propagate, &block_args(&failed));
                self.terminated = true;
            }
            Stmt::Whole(slots, line) => {
                let mut fine = self.b.ins().iconst(types::I8, 1);
                let infinity = self.b.ins().f64const(f64::INFINITY);
                for slot in slots {
                    let value = self.b.use_var(self.locals[*slot as usize]);
                    let whole = self.b.ins().trunc(value);
                    let integral = self.b.ins().fcmp(FloatCC::Equal, value, whole);
                    let magnitude = self.b.ins().fabs(value);
                    let finite = self.b.ins().fcmp(FloatCC::LessThan, magnitude, infinity);
                    let both = self.b.ins().band(integral, finite);
                    fine = self.b.ins().band(fine, both);
                }
                let bad = self.b.create_block();
                let good = self.b.create_block();
                self.b.ins().brif(fine, good, &[], bad, &[]);
                self.b.switch_to_block(bad);
                self.b.seal_block(bad);
                self.fault(NOT_WHOLE, *line);
                let failed = failure_values(&mut self.b, &self.kernel.flat_returns());
                self.b.ins().jump(self.propagate, &block_args(&failed));
                self.b.switch_to_block(good);
                self.b.seal_block(good);
            }
            Stmt::Begin {
                counter,
                limit,
                fresh,
            } => {
                if self.pause.is_none() {
                    return self.block(fresh);
                }
                let first = self.b.create_block();
                let again = self.b.create_block();
                let ready = self.b.create_block();
                let turns = self.turns();
                let left = self
                    .b
                    .ins()
                    .load(types::I64, MemFlagsData::trusted(), turns, AGAIN);
                self.b.ins().brif(left, again, &[], first, &[]);
                self.b.switch_to_block(again);
                self.b.seal_block(again);
                for (slot, offset) in [(Some(counter), NEXT), (limit.as_ref(), END)] {
                    if let Some(slot) = slot {
                        let value =
                            self.b
                                .ins()
                                .load(types::F64, MemFlagsData::trusted(), turns, offset);
                        self.b.def_var(self.locals[*slot as usize], value);
                    }
                }
                self.b.ins().jump(ready, &[]);
                self.b.switch_to_block(first);
                self.b.seal_block(first);
                self.block(fresh);
                self.b.ins().jump(ready, &[]);
                self.b.switch_to_block(ready);
                self.b.seal_block(ready);
            }
            Stmt::For {
                counter,
                limit,
                var,
                body,
            } => {
                let header = self.b.create_block();
                let inner = self.b.create_block();
                let latch = self.b.create_block();
                let after = self.b.create_block();
                let start = self.b.use_var(self.locals[*counter as usize]);
                let start = self.b.ins().fcvt_to_sint_sat(types::I64, start);
                let end = self.b.use_var(self.locals[*limit as usize]);
                let end = self.b.ins().fcvt_to_sint_sat(types::I64, end);
                let at = self.b.declare_var(types::I64);
                self.b.def_var(at, start);
                let piece = self.in_pieces(body).then(|| {
                    let stop = self.b.declare_var(types::I64);
                    self.b.def_var(stop, start);
                    (stop, self.b.create_block())
                });
                self.b.ins().jump(header, &[]);
                self.b.switch_to_block(header);
                let current = self.b.use_var(at);
                let (bound, done) = match piece {
                    Some((stop, piece)) => (self.b.use_var(stop), piece),
                    None => (end, after),
                };
                let more = self.b.ins().icmp(IntCC::SignedLessThan, current, bound);
                self.b.ins().brif(more, inner, &[], done, &[]);
                self.b.switch_to_block(inner);
                self.b.seal_block(inner);
                let current = self.b.use_var(at);
                let current = self.b.ins().fcvt_from_sint(types::F64, current);
                self.b.def_var(self.locals[*var as usize], current);
                self.loops.push((latch, after));
                self.terminated = false;
                self.turn = Some((*var, at));
                self.block(body);
                if !self.terminated {
                    self.b.ins().jump(latch, &[]);
                }
                self.loops.pop();
                self.b.switch_to_block(latch);
                self.b.seal_block(latch);
                let current = self.b.use_var(at);
                let next = self.b.ins().iadd_imm_s(current, 1);
                self.b.def_var(at, next);
                if let Some((stop, piece)) = piece {
                    self.b.ins().jump(header, &[]);
                    self.b.switch_to_block(piece);
                    self.b.seal_block(piece);
                    let current = self.b.use_var(at);
                    let limit = self.b.use_var(self.locals[*limit as usize]);
                    let more = self.b.ins().icmp(IntCC::SignedLessThan, current, end);
                    self.next_piece(more, after, (current, limit));
                    let left = self.b.ins().isub(end, current);
                    let most = self.b.ins().iconst(types::I64, PIECE);
                    let turns = self.b.ins().umin(left, most);
                    let near = self.b.ins().iadd(current, turns);
                    self.b.def_var(stop, near);
                    self.b.ins().jump(header, &[]);
                } else {
                    let limit = self.b.use_var(self.locals[*limit as usize]);
                    self.next_turn(header, Some((next, limit)));
                }
                self.b.seal_block(header);
                self.b.switch_to_block(after);
                self.b.seal_block(after);
                self.terminated = false;
            }
            Stmt::Break => {
                let (_, after) = self.loops.last().expect("break inside a loop");
                self.b.ins().jump(*after, &[]);
                self.terminated = true;
            }
            Stmt::Continue => {
                let (header, _) = self.loops.last().expect("continue inside a loop");
                self.b.ins().jump(*header, &[]);
                self.terminated = true;
            }
        }
    }

    fn branch(&mut self, condition: &Expr, then: Block, otherwise: Block) {
        match condition {
            Expr::Not(inner) => self.branch(inner, otherwise, then),
            Expr::And(left, right) | Expr::Or(left, right) => {
                let rest = self.b.create_block();
                if matches!(condition, Expr::And(..)) {
                    self.branch(left, rest, otherwise);
                } else {
                    self.branch(left, then, rest);
                }
                self.b.switch_to_block(rest);
                self.b.seal_block(rest);
                self.branch(right, then, otherwise);
            }
            _ => {
                let condition = self.scalar(condition);
                self.b.ins().brif(condition, then, &[], otherwise, &[]);
            }
        }
    }

    fn literal(&mut self, text: &str) -> Value {
        let leaked: &'static String = Box::leak(Box::new(text.to_string()));
        self.b
            .ins()
            .iconst(types::I64, std::ptr::from_ref(leaked) as i64)
    }

    fn fault(&mut self, kind: u32, line: u32) {
        let kind = self.b.ins().iconst(types::I32, i64::from(kind));
        self.b
            .ins()
            .store(MemFlagsData::trusted(), kind, self.state, 4);
        let line = self.b.ins().iconst(types::I32, i64::from(line));
        self.b
            .ins()
            .store(MemFlagsData::trusted(), line, self.state, 8);
    }

    fn globals(&mut self) -> Value {
        self.b
            .ins()
            .load(types::I64, MemFlagsData::trusted(), self.state, 32)
    }

    fn wrote(&mut self) {
        let one = self.b.ins().iconst(types::I32, 1);
        self.b
            .ins()
            .store(MemFlagsData::trusted(), one, self.state, 12);
    }

    fn list_address(&mut self, base: u32, elem: Elem, index: Value, line: Option<u32>) -> Value {
        let data = self.b.use_var(self.locals[base as usize + 1]);
        let len = self.b.use_var(self.locals[base as usize + 2]);
        self.checked_address(data, len, elem, index, line)
    }

    fn row(&mut self, base: u32, index: Value, line: Option<u32>) -> [Value; 2] {
        let address = self.list_address(base, Elem::List, index, line);
        let data = self
            .b
            .ins()
            .load(types::I64, MemFlagsData::trusted(), address, 0);
        let len = self
            .b
            .ins()
            .load(types::F64, MemFlagsData::trusted(), address, 8);
        [data, len]
    }

    fn item_address(
        &mut self,
        list: u32,
        index: Value,
        offset: u32,
        line: Option<u32>,
    ) -> (Value, Kind) {
        let Kind::List(Elem::Struct(layout)) = self.kernel.locals[list as usize] else {
            unreachable!("an item belongs to a list of structs")
        };
        let fields = &self.kernel.layouts[layout as usize].1;
        let (width, kind) = (fields.len() as i64, fields[offset as usize].1);
        let data = self.b.use_var(self.locals[list as usize + 1]);
        if let Some(line) = line {
            let len = self.b.use_var(self.locals[list as usize + 2]);
            self.in_range(len, index, line);
        }
        let whole = self.whole(index);
        let row = self.b.ins().imul_imm_s(whole, width * 8);
        let row = self.b.ins().iadd(data, row);
        let address = self.b.ins().iadd_imm_s(row, i64::from(offset) * 8);
        (address, kind)
    }

    fn checked_address(
        &mut self,
        data: Value,
        len: Value,
        elem: Elem,
        index: Value,
        line: Option<u32>,
    ) -> Value {
        if let Some(line) = line {
            self.in_range(len, index, line);
        }
        let whole = self.whole(index);
        let bytes = self.b.ins().imul_imm_s(whole, size(elem).1);
        self.b.ins().iadd(data, bytes)
    }

    fn index(&mut self, index: &Expr, line: Option<u32>) -> Value {
        if line.is_none()
            && let Some((var, at)) = self.turn
            && let Some(by) = offset(index, var)
        {
            let at = self.b.use_var(at);
            return self.b.ins().iadd_imm_s(at, by as i64);
        }
        self.scalar(index)
    }

    fn whole(&mut self, index: Value) -> Value {
        if self.b.func.dfg.value_type(index) == types::I64 {
            return index;
        }
        self.b.ins().fcvt_to_sint_sat(types::I64, index)
    }

    fn in_range(&mut self, len: Value, index: Value, line: u32) {
        let zero = self.b.ins().f64const(0.0);
        let truncated = self.b.ins().trunc(index);
        let whole = self.b.ins().fcmp(FloatCC::Equal, index, truncated);
        let nonnegative = self.b.ins().fcmp(FloatCC::GreaterThanOrEqual, index, zero);
        let in_range = self.b.ins().fcmp(FloatCC::LessThan, index, len);
        let both = self.b.ins().band(whole, nonnegative);
        let fine = self.b.ins().band(both, in_range);
        let bad = self.b.create_block();
        let good = self.b.create_block();
        self.b.ins().brif(fine, good, &[], bad, &[]);
        self.b.switch_to_block(bad);
        self.b.seal_block(bad);
        self.fault(OUT_OF_RANGE, line);
        self.b
            .ins()
            .store(MemFlagsData::trusted(), index, self.state, 16);
        self.b
            .ins()
            .store(MemFlagsData::trusted(), len, self.state, 24);
        let failed = failure_values(&mut self.b, &self.kernel.flat_returns());
        self.b.ins().jump(self.propagate, &block_args(&failed));
        self.b.switch_to_block(good);
        self.b.seal_block(good);
    }

    fn small_whole(&mut self, value: Value) -> Value {
        let truncated = self.b.ins().trunc(value);
        let whole = self.b.ins().fcmp(FloatCC::Equal, value, truncated);
        let limit = self.b.ins().f64const(9_007_199_254_740_992.0);
        let magnitude = self.b.ins().fabs(value);
        let small = self.b.ins().fcmp(FloatCC::LessThan, magnitude, limit);
        self.b.ins().band(whole, small)
    }

    fn whole_or_number(&mut self, expr: &Expr) -> Value {
        match expr {
            Expr::Num(n) if n.fract() == 0.0 && n.abs() < BIT_LIMIT as f64 => {
                self.b.ins().iconst(types::I64, *n as i64)
            }
            Expr::Bits(op, left, right, line) => {
                let left = self.whole_or_number(left);
                let right = self.whole_or_number(right);
                self.bits(*op, left, right, *line)
            }
            other => self.scalar(other),
        }
    }

    fn bits(&mut self, op: Op, left: Value, right: Value, line: u32) -> Value {
        let mut checks = Vec::new();
        let [a, b] = [left, right].map(|value| {
            if self.b.func.dfg.value_type(value) == types::I64 {
                return value;
            }
            let whole = self.b.ins().fcvt_to_sint_sat(types::I64, value);
            let back = self.b.ins().fcvt_from_sint(types::F64, whole);
            checks.push(self.b.ins().fcmp(FloatCC::Equal, value, back));
            checks.push(self.fits_bits(whole));
            whole
        });
        let result = match op {
            Op::BitAnd => self.b.ins().band(a, b),
            Op::BitOr => self.b.ins().bor(a, b),
            Op::ShiftLeft => self.b.ins().ishl(a, b),
            Op::ShiftRight => self.b.ins().sshr(a, b),
            _ => self.b.ins().bxor(a, b),
        };
        if matches!(op, Op::ShiftLeft | Op::ShiftRight) {
            let most = self.b.ins().iconst(types::I64, 53);
            checks.push(self.b.ins().icmp(IntCC::UnsignedLessThanOrEqual, b, most));
        }
        if op == Op::ShiftLeft {
            let back = self.b.ins().sshr(result, b);
            checks.push(self.b.ins().icmp(IntCC::Equal, back, a));
            checks.push(self.fits_bits(result));
        }
        let Some(fine) = checks.into_iter().reduce(|x, y| self.b.ins().band(x, y)) else {
            return result;
        };
        let bad = self.b.create_block();
        let good = self.b.create_block();
        self.b.set_cold_block(bad);
        self.b.ins().brif(fine, good, &[], bad, &[]);
        self.b.switch_to_block(bad);
        self.b.seal_block(bad);
        let place = BIT_OPS.iter().position(|known| *known == op);
        self.fault(BITS + place.unwrap_or_default() as u32, line);
        for (value, at) in [(left, 16), (right, 24)] {
            let number = if self.b.func.dfg.value_type(value) == types::I64 {
                self.b.ins().fcvt_from_sint(types::F64, value)
            } else {
                value
            };
            self.b
                .ins()
                .store(MemFlagsData::trusted(), number, self.state, at);
        }
        let failed = failure_values(&mut self.b, &self.kernel.flat_returns());
        self.b.ins().jump(self.propagate, &block_args(&failed));
        self.b.switch_to_block(good);
        self.b.seal_block(good);
        result
    }

    fn fits_bits(&mut self, whole: Value) -> Value {
        let above = self.b.ins().sshr_imm_u(whole, 53);
        let sign = self.b.ins().sshr_imm_u(whole, 63);
        self.b.ins().icmp(IntCC::Equal, above, sign)
    }

    fn remainder(&mut self, left: Value, right: Value) -> Value {
        let zero = self.b.ins().f64const(0.0);
        let nonzero = self.b.ins().fcmp(FloatCC::NotEqual, right, zero);
        let whole = self.small_whole(right);
        let divides = self.b.ins().band(whole, nonzero);
        let whole = self.small_whole(left);
        let fast = self.b.ins().band(whole, divides);
        let quick = self.b.create_block();
        let slow = self.b.create_block();
        let merge = self.b.create_block();
        self.b.append_block_param(merge, types::F64);
        self.b.ins().brif(fast, quick, &[], slow, &[]);
        self.b.switch_to_block(quick);
        self.b.seal_block(quick);
        let left_int = self.b.ins().fcvt_to_sint_sat(types::I64, left);
        let right_int = self.b.ins().fcvt_to_sint_sat(types::I64, right);
        let rem = self.b.ins().srem(left_int, right_int);
        let rem = self.b.ins().fcvt_from_sint(types::F64, rem);
        let signed = self.b.ins().fcopysign(rem, left);
        self.b.ins().jump(merge, &[signed.into()]);
        self.b.switch_to_block(slow);
        self.b.seal_block(slow);
        self.b
            .ins()
            .call(self.remainder, &[self.state, left, right]);
        let exact = self
            .b
            .ins()
            .load(types::F64, MemFlagsData::trusted(), self.state, REMAINDER);
        self.b.ins().jump(merge, &[exact.into()]);
        self.b.switch_to_block(merge);
        self.b.seal_block(merge);
        self.b.block_params(merge)[0]
    }

    fn inline(&mut self, callee: &'a Kernel, args: &[Value]) -> Vec<Value> {
        let caller = self.kernel;
        let after = self.b.create_block();
        let propagate = self.b.create_block();
        for kind in callee.flat_returns() {
            self.b.append_block_param(after, ty(kind));
            self.b.append_block_param(propagate, ty(kind));
        }
        let locals = bind(&mut self.b, callee, args, self.texts);
        let locals = std::mem::replace(&mut self.locals, locals);
        let exit = std::mem::replace(&mut self.exit, after);
        let outer = std::mem::replace(&mut self.propagate, propagate);
        let turn = self.turn.take();
        self.kernel = callee;
        self.inlined += 1;

        let room = i64::from(MAX_DEPTH - self.inlined);
        let too_deep = self
            .b
            .ins()
            .icmp_imm_s(IntCC::SignedGreaterThan, self.deeper, room);
        let overflow = self.b.create_block();
        let body = self.b.create_block();
        self.b.ins().brif(too_deep, overflow, &[], body, &[]);
        self.b.switch_to_block(overflow);
        self.b.seal_block(overflow);
        self.fault(TOO_DEEP, 0);
        let failed = failure_values(&mut self.b, &callee.flat_returns());
        self.b.ins().jump(propagate, &block_args(&failed));
        self.b.switch_to_block(body);
        self.b.seal_block(body);
        self.block(&callee.body);
        if !self.terminated {
            let failed = failure_values(&mut self.b, &callee.flat_returns());
            self.b.ins().jump(after, &block_args(&failed));
        }

        self.inlined -= 1;
        self.kernel = caller;
        self.turn = turn;
        self.propagate = outer;
        self.exit = exit;
        self.locals = locals;
        self.b.switch_to_block(propagate);
        self.b.seal_block(propagate);
        let failed = failure_values(&mut self.b, &caller.flat_returns());
        self.b.ins().jump(outer, &block_args(&failed));
        self.b.switch_to_block(after);
        self.b.seal_block(after);
        self.terminated = false;
        self.b.block_params(after).to_vec()
    }

    fn expression(&mut self, expr: &Expr) -> Vec<Value> {
        let value = match expr {
            Expr::Num(n) => self.b.ins().f64const(*n),
            Expr::Bool(flag) => self.b.ins().iconst(types::I8, i64::from(*flag)),
            Expr::Local(slot) => {
                if matches!(self.kernel.locals.get(*slot as usize), Some(Kind::List(_))) {
                    return (0..3)
                        .map(|part| self.b.use_var(self.locals[*slot as usize + part]))
                        .collect();
                }
                self.b.use_var(self.locals[*slot as usize])
            }
            Expr::Global(at) => {
                let raw = if let Some(held) = self.held.get(*at as usize) {
                    self.b.use_var(*held)
                } else {
                    let globals = self.globals();
                    let at = 8 * *at as i32;
                    self.b
                        .ins()
                        .load(types::F64, MemFlagsData::trusted(), globals, at)
                };
                match self.kernel.globals[*at as usize].1 {
                    Kind::Bool => {
                        let zero = self.b.ins().f64const(0.0);
                        self.b.ins().fcmp(FloatCC::NotEqual, raw, zero)
                    }
                    _ => raw,
                }
            }
            Expr::Struct(base, _) => {
                let fields = self
                    .kernel
                    .struct_fields(*base)
                    .expect("struct base was validated above")
                    .len();
                return (0..fields)
                    .map(|at| self.b.use_var(self.locals[*base as usize + at]))
                    .collect();
            }
            Expr::GetField(base, offset) => self
                .b
                .use_var(self.locals[*base as usize + *offset as usize]),
            Expr::ListLen(base) => self.b.use_var(self.locals[*base as usize + 2]),
            Expr::TextLen(slot) => self.b.use_var(self.locals[*slot as usize + 1]),
            Expr::ItemField(list, index, offset, line) => {
                let index = self.index(index, *line);
                let (address, kind) = self.item_address(*list, index, *offset, *line);
                let raw = self
                    .b
                    .ins()
                    .load(types::F64, MemFlagsData::trusted(), address, 0);
                match kind {
                    Kind::Bool => {
                        let zero = self.b.ins().f64const(0.0);
                        self.b.ins().fcmp(FloatCC::NotEqual, raw, zero)
                    }
                    _ => raw,
                }
            }
            Expr::IndexList(base, Elem::List, index, line) => {
                let index = self.index(index, *line);
                let [data, len] = self.row(*base, index, *line);
                let handle = self.b.ins().iconst(types::I64, 0);
                return vec![handle, data, len];
            }
            Expr::IndexRow(base, row, column, row_line, line) => {
                let row = self.index(row, *row_line);
                let [data, len] = self.row(*base, row, *row_line);
                let column = self.scalar(column);
                let address = self.checked_address(data, len, Elem::Num, column, Some(*line));
                self.b
                    .ins()
                    .load(types::F64, MemFlagsData::trusted(), address, 0)
            }
            Expr::IndexList(base, elem, index, line) => {
                let index = self.index(index, *line);
                let address = self.list_address(*base, *elem, index, *line);
                self.b
                    .ins()
                    .load(size(*elem).0, MemFlagsData::trusted(), address, 0)
            }
            Expr::Neg(inner) => {
                let inner = self.scalar(inner);
                self.b.ins().fneg(inner)
            }
            Expr::Not(inner) => {
                let inner = self.scalar(inner);
                self.b.ins().bxor_imm_u(inner, 1)
            }
            Expr::IsWhole(inner) => {
                let inner = self.scalar(inner);
                let whole = self.b.ins().trunc(inner);
                self.b.ins().fcmp(FloatCC::Equal, inner, whole)
            }
            Expr::Arith(op, left, right) => {
                let left = self.scalar(left);
                let right = self.scalar(right);
                match op {
                    Arith::Add => self.b.ins().fadd(left, right),
                    Arith::Sub => self.b.ins().fsub(left, right),
                    Arith::Mul => self.b.ins().fmul(left, right),
                    Arith::Div => self.b.ins().fdiv(left, right),
                    Arith::Rem => self.remainder(left, right),
                }
            }
            Expr::Bits(..) => {
                let bits = self.whole_or_number(expr);
                self.b.ins().fcvt_from_sint(types::F64, bits)
            }
            Expr::Compare(cmp, Kind::Num, left, right) => {
                let left = self.scalar(left);
                let right = self.scalar(right);
                let cc = match cmp {
                    Cmp::Eq => FloatCC::Equal,
                    Cmp::Ne => FloatCC::NotEqual,
                    Cmp::Lt => FloatCC::LessThan,
                    Cmp::Le => FloatCC::LessThanOrEqual,
                    Cmp::Gt => FloatCC::GreaterThan,
                    Cmp::Ge => FloatCC::GreaterThanOrEqual,
                };
                self.b.ins().fcmp(cc, left, right)
            }
            Expr::Compare(cmp, Kind::Bool, left, right) => {
                let left = self.scalar(left);
                let right = self.scalar(right);
                let cc = match cmp {
                    Cmp::Eq => IntCC::Equal,
                    Cmp::Ne => IntCC::NotEqual,
                    Cmp::Lt => IntCC::UnsignedLessThan,
                    Cmp::Le => IntCC::UnsignedLessThanOrEqual,
                    Cmp::Gt => IntCC::UnsignedGreaterThan,
                    Cmp::Ge => IntCC::UnsignedGreaterThanOrEqual,
                };
                self.b.ins().icmp(cc, left, right)
            }
            Expr::Compare(
                _,
                Kind::Struct(_) | Kind::List(_) | Kind::Closure | Kind::Text | Kind::None,
                _,
                _,
            ) => {
                unreachable!("struct and list comparison is not lowered")
            }
            Expr::And(left, right) | Expr::Or(left, right) => {
                let is_and = matches!(expr, Expr::And(..));
                let left = self.scalar(left);
                let rest = self.b.create_block();
                let merge = self.b.create_block();
                self.b.append_block_param(merge, types::I8);
                if is_and {
                    self.b.ins().brif(left, rest, &[], merge, &[left.into()]);
                } else {
                    self.b.ins().brif(left, merge, &[left.into()], rest, &[]);
                }
                self.b.switch_to_block(rest);
                self.b.seal_block(rest);
                let right = self.scalar(right);
                self.b.ins().jump(merge, &[right.into()]);
                self.b.switch_to_block(merge);
                self.b.seal_block(merge);
                self.b.block_params(merge)[0]
            }
            Expr::Call(index, args) => {
                let mut values = vec![self.state];
                for arg in args {
                    values.extend(self.expression(arg));
                }
                if self.kernels[*index as usize].small {
                    return self.inline(&self.kernels[*index as usize], &values[1..]);
                }
                let call = self.b.ins().call(self.callees[*index as usize], &values);
                let results = self.b.inst_results(call).to_vec();
                let error = self
                    .b
                    .ins()
                    .load(types::I32, MemFlagsData::trusted(), self.state, 4);
                let fine = self.b.create_block();
                let failed = failure_values(&mut self.b, &self.kernel.flat_returns());
                self.b
                    .ins()
                    .brif(error, self.propagate, &block_args(&failed), fine, &[]);
                self.b.switch_to_block(fine);
                self.b.seal_block(fine);
                return results;
            }
        };
        vec![value]
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::interpreter::{Interpreter, Value};
    use crate::kernel::{Source, group};
    use crate::lexer::lex;
    use crate::parser::{Expr as Ast, Parser, Stmt as AstStmt};

    fn sources(program: &str) -> Vec<Rc<Source>> {
        let block = Parser::new(lex(program).unwrap()).parse_program().unwrap();
        block
            .into_iter()
            .filter_map(|(_, stmt)| match stmt {
                AstStmt::Let(
                    name,
                    _,
                    Ast::Function {
                        params,
                        param_types,
                        defaults,
                        returns,
                        body,
                        ..
                    },
                ) => Some(Rc::new(Source {
                    name,
                    params,
                    param_types,
                    defaults,
                    returns,
                    looping: crate::kernel::has_loop(&body),
                    body,
                    captures: Vec::new(),
                })),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_function_whose_frame_a_deep_recursion_has_no_room_for_is_not_compiled() {
        let compiled = |live: usize| {
            let kept: String = (0..live)
                .map(|i| format!("let v{i} = deep(n - {i})\n"))
                .collect();
            let used: String = (0..live).map(|i| format!("r = r + v{i}\n")).collect();
            let program = format!(
                "fn deep(n: number) -> number {{\nif n == 0 {{\nreturn 0\n}}\n{kept}let r = deep(n - 1)\n{used}return r\n}}"
            );
            let sources = sources(&program);
            let kernels = group(
                "deep",
                &|_| sources.first().cloned(),
                &[],
                crate::kernel::Builtins::ALL,
                &|_| None,
            )
            .unwrap();
            compile(&kernels).map(|_| ())
        };
        assert_eq!(compiled(100), Ok(()));
        assert_eq!(compiled(1_700), Err("frame-too-large".to_string()));
    }

    #[test]
    fn threads_that_are_no_workers_share_the_code_of_the_same_kernel() {
        let code = |program: &'static str| {
            std::thread::spawn(move || {
                let sources = sources(program);
                let find = |name: &str| sources.iter().find(|s| s.name == name).cloned();
                let builtins = crate::kernel::Builtins::ALL;
                let kernels = group("shared", &find, &[], builtins, &|_| None).unwrap();
                crate::native::targets(&kernels).unwrap()[0] as usize
            })
            .join()
            .unwrap()
        };
        let one = "fn shared(n: number) -> number {\n    return n * 7 + 1\n}";
        let other = "fn shared(n: number) -> number {\n    return n * 7 + 2\n}";
        assert_eq!(code(one), code(one));
        assert_ne!(code(one), code(other));
    }

    fn native(program: &str, root: &str, args: &[f64]) -> (f64, Context) {
        let block = Parser::new(lex(program).unwrap()).parse_program().unwrap();
        let structs = crate::kernel::struct_layouts(&block);
        let sources = sources(program);
        let kernels = group(
            root,
            &|name| sources.iter().find(|s| s.name == name).cloned(),
            &structs,
            crate::kernel::Builtins::ALL,
            &|_| None,
        )
        .unwrap();
        let compiled = compile(&kernels).unwrap();
        let mut context = Context::default();
        let mut args = args.to_vec();
        let mut out = [0.0; 16];
        // SAFETY: the entry was produced by `compile` for `kernels[0]`, `args`
        // holds one f64 per flat parameter, and `out` holds 16 f64 slots.
        let result =
            unsafe { (compiled[0].entry)(&raw mut context, args.as_mut_ptr(), out.as_mut_ptr()) };
        (result, context)
    }

    fn native_value(program: &str, root: &str, args: Vec<Value>) -> Option<f64> {
        let block = Parser::new(lex(program).unwrap()).parse_program().unwrap();
        let structs = crate::kernel::struct_layouts(&block);
        let sources = sources(program);
        let kernels = group(
            root,
            &|name| sources.iter().find(|s| s.name == name).cloned(),
            &structs,
            crate::kernel::Builtins::ALL,
            &|_| None,
        )
        .unwrap();
        let compiled = compile(&kernels).unwrap();
        let native = crate::native::Native {
            target: compiled[0].entry,
            kernel: Box::leak(Box::new(kernels[0].clone())),
            arity: kernels[0].arity() as u8,
            bool_params: 0,
            plain: false,
            returns: kernels[0].signature.returns,
            shape: None,
            generation: 0,
            bindings: &[],
        };
        let globals = crate::value::Globals::default().store();
        let called = crate::native::call(&native, &args, &globals, 0);
        called.ok().flatten().map(|value| match value {
            Value::Number(n) => n,
            other => panic!("unexpected {other:?}"),
        })
    }

    fn interpreted(program: &str, call: &str) -> f64 {
        let source = format!("{program}\n{call}");
        let block = Parser::new(lex(&source).unwrap()).parse_program().unwrap();
        match Interpreter::new().run_main(&block).unwrap() {
            Some(Value::Number(n)) => n,
            Some(Value::Bool(b)) => f64::from(b),
            other => panic!("unexpected {other:?}"),
        }
    }

    fn agree(program: &str, root: &str, args: &[f64]) {
        let sources = sources(program);
        let source = sources.iter().find(|s| s.name == root).unwrap();
        let shown: Vec<String> = args
            .iter()
            .zip(&source.param_types)
            .map(|(a, ty)| match ty {
                Some(crate::parser::Type::Bool) => (*a != 0.0).to_string(),
                _ if a.is_nan() => "0 / 0".to_string(),
                _ if a.is_infinite() => "1 / 0".to_string(),
                _ => a.to_string(),
            })
            .collect();
        let call = format!("{root}({})", shown.join(", "));
        let (got, context) = native(program, root, args);
        assert_eq!(context.error, 0, "{call} failed natively");
        assert_eq!(context.depth, 0, "{call} left the depth counter unbalanced");
        let want = interpreted(program, &call);
        assert!(
            got == want || (got.is_nan() && want.is_nan()),
            "{call}: native {got}, interpreter {want}"
        );
    }

    fn native_struct(program: &str, root: &str, args: &[f64], count: usize) -> Vec<f64> {
        let block = Parser::new(lex(program).unwrap()).parse_program().unwrap();
        let structs = crate::kernel::struct_layouts(&block);
        let sources = sources(program);
        let kernels = group(
            root,
            &|name| sources.iter().find(|s| s.name == name).cloned(),
            &structs,
            crate::kernel::Builtins::ALL,
            &|_| None,
        )
        .unwrap();
        let compiled = compile(&kernels).unwrap();
        let mut context = Context::default();
        let mut args = args.to_vec();
        let mut out = [0.0; 16];
        // SAFETY: the entry was produced by `compile` for `kernels[0]`, `args`
        // holds one f64 per flat parameter, and `out` holds 16 f64 slots.
        unsafe {
            (compiled[0].entry)(&raw mut context, args.as_mut_ptr(), out.as_mut_ptr());
        }
        assert_eq!(context.error, 0);
        assert_eq!(context.depth, 0);
        out[..count].to_vec()
    }

    fn interpreted_values(program: &str, call: &str) -> Vec<f64> {
        let source = format!("{program}\n{call}");
        let block = Parser::new(lex(&source).unwrap()).parse_program().unwrap();
        match Interpreter::new().run_main(&block).unwrap() {
            Some(Value::Instance(instance)) => instance
                .fields()
                .iter()
                .map(|field| match field {
                    Value::Number(n) => *n,
                    Value::Bool(b) => f64::from(*b),
                    other => panic!("unexpected field {other:?}"),
                })
                .collect(),
            other => panic!("unexpected {other:?}"),
        }
    }

    fn agree_struct(program: &str, root: &str, flat_args: &[f64], call: &str) {
        let (got, context) = native(program, root, flat_args);
        assert_eq!(context.error, 0, "{call} failed natively");
        assert_eq!(context.depth, 0, "{call} left the depth counter unbalanced");
        let want = interpreted(program, call);
        assert!(got == want, "{call}: native {got}, interpreter {want}");
    }

    #[test]
    fn groups_compiled_one_after_another_do_not_start_at_the_same_place_in_a_page() {
        let sources = sources("fn same(n) {\n    return n\n}");
        let kernels = group(
            "same",
            &|name| sources.iter().find(|s| s.name == name).cloned(),
            &[],
            crate::kernel::Builtins::ALL,
            &|_| None,
        )
        .unwrap();
        let places: std::collections::HashSet<usize> = (0..12)
            .map(|_| compile(&kernels).unwrap()[0].entry as usize % 4096)
            .collect();
        assert!(places.len() >= 6, "{places:?}");
    }

    const FIB: &str = "fn fib(n) {\n    if n < 2 {\n        return n\n    }\n    return fib(n - 1) + fib(n - 2)\n}";

    #[test]
    fn recursion_and_arithmetic_match_the_interpreter() {
        agree(FIB, "fib", &[20.0]);
        let work = "fn work(n) {\n    let a = 0\n    let b = 1\n    let i = 0\n    while i < n {\n        a = a + b\n        b = b + 1\n        i = i + 1\n    }\n    return a % 1000\n}";
        agree(work, "work", &[1000.0]);
        let remainder = "fn rem(a, b) {\n    return a % b\n}";
        for (a, b) in [
            (7.0, 3.0),
            (-7.0, 3.0),
            (7.5, 2.0),
            (1e300, 7.0),
            (5.0, 0.0),
            (-4.0, 2.0),
            (0.0, -3.0),
            (-0.0, 3.0),
            (9_007_199_254_740_993.0, 10.0),
            (f64::INFINITY, 7.0),
            (4.0, f64::INFINITY),
            (f64::NAN, 2.0),
        ] {
            agree(remainder, "rem", &[a, b]);
        }
        let ranged = "fn total(n) {\n    let t = 0\n    for i in range(n) {\n        t = t + i\n    }\n    return t\n}";
        agree(ranged, "total", &[4.0]);
        for bad in [2.5, f64::NAN, f64::INFINITY] {
            let (result, context) = native(ranged, "total", &[bad]);
            assert!(
                result.is_nan() && context.error == NOT_WHOLE && context.line == 3,
                "range({bad}) must fail natively"
            );
        }
        let division = "fn div(a, b) {\n    return a / b + -a\n}";
        agree(division, "div", &[1.0, 0.0]);
        agree(division, "div", &[9.0, 4.0]);
    }

    #[test]
    fn a_remainder_keeps_every_bit() {
        let big = 9_007_199_254_740_992.0;
        let mut values = vec![0.0, 1.0, 6.0, 7.0, 7.5, 49.0, 1e9 + 7.0, 1e300, 5e-324];
        values.extend([
            big - 1.0,
            big,
            big + 2.0,
            big * 512.0,
            big * 1024.0,
            big * 2048.0,
        ]);
        values.extend([f64::INFINITY, f64::NAN, f64::MAX, f64::MIN_POSITIVE]);
        values.extend(values.clone().iter().map(|value| -value));
        for divisor in [
            1.0,
            2.0,
            3.0,
            7.0,
            10.0,
            64.0,
            1e9 + 7.0,
            big - 1.0,
            big,
            2.5,
            0.0,
        ] {
            let program = format!("fn rem(n) {{\n    return n % {divisor}\n}}");
            for value in &values {
                let (got, context) = native(&program, "rem", &[*value]);
                let want = value % divisor;
                assert_eq!(context.error, 0);
                assert!(
                    got.to_bits() == want.to_bits() || (got.is_nan() && want.is_nan()),
                    "{value} % {divisor}: native {got}, expected {want}"
                );
            }
        }
    }

    #[test]
    fn bools_loops_and_short_circuits_match_the_interpreter() {
        let program = "fn is_even(n: number) -> bool {\n    if n == 0 {\n        return true\n    }\n    return is_odd(n - 1)\n}\nfn is_odd(n: number) -> bool {\n    if n == 0 {\n        return false\n    }\n    return is_even(n - 1)\n}\nfn pick(flag: bool, a: number, b: number) -> number {\n    if flag && a > b || !flag && a < b {\n        return a\n    }\n    return b\n}\nfn count(limit: number) -> number {\n    let total = 0\n    let i = 0\n    while true {\n        i = i + 1\n        if i > limit {\n            break\n        }\n        if i % 2 == 0 {\n            continue\n        }\n        total = total + i\n    }\n    return total\n}\nfn same(a: bool, b: bool) -> bool {\n    return a == b && !(a != b)\n}";
        agree(program, "is_even", &[11.0]);
        agree(program, "is_odd", &[11.0]);
        agree(program, "pick", &[1.0, 3.0, 2.0]);
        agree(program, "pick", &[0.0, 3.0, 2.0]);
        agree(program, "count", &[10.0]);
        agree(program, "same", &[1.0, 1.0]);
        agree(program, "same", &[1.0, 0.0]);
    }

    #[test]
    fn runaway_recursion_is_an_error_not_a_crash() {
        let forever = "fn forever(n) {\n    return forever(n + 1)\n}";
        let (result, context) = native(forever, "forever", &[0.0]);
        assert!(result.is_nan());
        assert_eq!(context.error, TOO_DEEP);
        assert_eq!(context.depth, 0);
    }

    #[test]
    fn flat_struct_field_reads_match_the_interpreter() {
        let program = "struct Point {\n    x: number,\n    y: number,\n}\nfn norm(n: number) -> number {\n    let p = Point { x: n, y: 2 }\n    return p.x * p.y + p.x - p.y\n}";
        agree(program, "norm", &[3.0]);
        agree(program, "norm", &[7.5]);
    }

    #[test]
    fn flat_struct_writes_and_bool_fields_match_the_interpreter() {
        let program = "struct Point {\n    x: number,\n    y: number,\n}\nstruct Flags {\n    on: bool,\n    extra: bool,\n}\nfn bump(n: number) -> number {\n    let p = Point { x: n, y: 1 }\n    p.x = p.x + 10\n    p.y = p.y * 2\n    return p.x * p.y\n}\nfn pick(flag: bool) -> number {\n    let f = Flags { on: flag, extra: !flag }\n    if f.on && !f.extra {\n        return 1\n    }\n    return 0\n}";
        agree(program, "bump", &[3.0]);
        agree(program, "pick", &[1.0]);
        agree(program, "pick", &[0.0]);
    }

    #[test]
    fn flat_struct_literals_out_of_declaration_order_match_the_interpreter() {
        let program = "struct Point {\n    x: number,\n    y: number,\n}\nfn swapped(n: number) -> number {\n    let p = Point { y: 100, x: n }\n    return p.x - p.y\n}";
        agree(program, "swapped", &[1.0]);
        agree(program, "swapped", &[250.0]);
    }

    #[test]
    fn lists_of_numbers_match_the_interpreter() {
        let program = "fn total(items: list<number>) -> number {\n    let sum = 0\n    let i = 0\n    let n = len(items)\n    while i < n {\n        sum = sum + items[i]\n        i = i + 1\n    }\n    items[0] = items[0] + 1\n    return sum + items[len(items) - 1]\n}\nfn at(items: list<number>, i: number) -> number {\n    return items[i]\n}";
        for values in [vec![10.0, 20.0, 30.0], vec![0.0], vec![-1.5, 2.5]] {
            let shown = values
                .iter()
                .map(std::string::ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            let got = native_value(
                program,
                "total",
                vec![Value::list(values.into_iter().map(Value::Number).collect())],
            )
            .unwrap();
            let want = interpreted(program, &format!("total([{shown}])"));
            assert_eq!(got, want, "total([{shown}])");
        }
        let values = vec![Value::Number(1.0), Value::Number(2.0)];
        assert_eq!(
            native_value(program, "at", vec![Value::list(values), Value::Number(1.0)]),
            Some(2.0)
        );
        assert_eq!(
            native_value(
                program,
                "at",
                vec![Value::list(vec![Value::Number(1.0)]), Value::Number(1.0)]
            ),
            None,
            "an out-of-range index must fail the native call"
        );
        assert_eq!(
            native_value(
                program,
                "at",
                vec![Value::list(vec![Value::Number(1.0)]), Value::Number(0.5)]
            ),
            None,
            "a fractional index must fail the native call"
        );
        let source = format!("{program}\nat([10, 20, 30], 4)");
        let block = Parser::new(lex(&source).unwrap()).parse_program().unwrap();
        let error = Interpreter::new().run_main(&block).unwrap_err();
        assert_eq!(error.message, "index 4 is out of range, the length is 3");
    }

    #[test]
    fn list_kernels_reject_what_they_cannot_keep_in_step() {
        let program = "fn created(n: number) -> number {\n    let xs = [n, n + 1]\n    return xs[0]\n}\nfn strings(xs: list<string>) -> number {\n    return len(xs)\n}\nfn returned(n: number) -> list<number> {\n    return [n]\n}\nfn written(xs: list<number>) -> number {\n    xs[0] = \"a\"\n    return len(xs)\n}\nfn copied(xs: list<number>) -> number {\n    let ys = xs\n    push(ys, 1)\n    return len(xs)\n}\nfn inner(xs: list<number>) -> number {\n    push(xs, 1)\n    return len(xs)\n}\nfn outer(xs: list<number>) -> number {\n    return inner(xs) + len(xs)\n}\nfn again(xs: list<number>, n: number) -> number {\n    if n == 0 {\n        return len(xs)\n    }\n    push(xs, n)\n    return again(xs, n - 1)\n}\nfn pushes(xs: list<number>, n: number) -> number {\n    if n == 0 {\n        return len(xs)\n    }\n    push(xs, n)\n    return relay(xs, n - 1)\n}\nfn relay(xs: list<number>, n: number) -> number {\n    return pushes(xs, n)\n}\nfn mixed(xs: list<number>) -> number {\n    push(xs, true)\n    return len(xs)\n}\nfn looped(xs: list<number>) -> number {\n    let total = 0\n    for x in xs {\n        total = total + x\n    }\n    return total\n}";
        let block = Parser::new(lex(program).unwrap()).parse_program().unwrap();
        let structs = crate::kernel::struct_layouts(&block);
        let sources = sources(program);
        let find = |name: &str| sources.iter().find(|s| s.name == name).cloned();
        for root in [
            "created", "strings", "returned", "written", "outer", "again", "pushes", "mixed",
        ] {
            assert!(
                group(root, &find, &structs, crate::kernel::Builtins::ALL, &|_| {
                    None
                })
                .is_err(),
                "{root} must be rejected"
            );
        }
        for root in ["inner", "looped", "copied"] {
            assert!(
                group(root, &find, &structs, crate::kernel::Builtins::ALL, &|_| {
                    None
                })
                .is_ok(),
                "{root} must compile"
            );
        }
        let no_push = crate::kernel::Builtins {
            push: false,
            ..crate::kernel::Builtins::ALL
        };
        assert!(group("inner", &find, &structs, no_push, &|_| None).is_err());
    }

    fn loop_kernels(
        program: &str,
        vars: &[(&str, Kind)],
    ) -> Result<Vec<Kernel>, crate::kernel::Rejected> {
        let block = Parser::new(lex(program).unwrap()).parse_program().unwrap();
        let sources = sources(program);
        let (line, stmt) = block
            .iter()
            .find(|(_, stmt)| matches!(stmt, AstStmt::For(..) | AstStmt::While(..)))
            .unwrap()
            .clone();
        let source = crate::kernel::LoopSource {
            owner: "main".to_string(),
            line,
            index: 0,
            stmt,
            vars: vars
                .iter()
                .enumerate()
                .map(|(at, (name, _))| (name.to_string(), crate::kernel::Place::Local(at as u32)))
                .collect(),
            tier: std::cell::Cell::new(crate::native::Tier::default()),
            woven: std::cell::Cell::default(),
        };
        let kinds: Vec<Kind> = vars.iter().map(|(_, kind)| *kind).collect();
        crate::kernel::group_loop(
            &source,
            &kinds,
            &|name| sources.iter().find(|s| s.name == name).cloned(),
            &crate::kernel::struct_layouts(&block),
            crate::kernel::Builtins::ALL,
            &|_| None,
            &[],
        )
    }

    #[test]
    fn lists_of_structs_lower_by_field_and_refuse_the_rest() {
        let header = "struct P {\n    x: number,\n    on: bool,\n}\nfn first(xs: list<number>) -> number {\n    return xs[0]\n}\nfn weigh(p: P) -> number {\n    return p.x\n}\n";
        let ps = ("ps", Kind::List(Elem::Struct(0)));
        let qs = ("qs", Kind::List(Elem::Struct(0)));
        let total = ("total", Kind::Num);
        let n = ("n", Kind::Num);
        for body in [
            "for p in ps {\n        if p.on {\n            total = total + p.x\n        }\n        p.x = total\n        p.on = !p.on\n    }",
            "ps[i].x = ps[(i + 1) % len(ps)].x + total\n    ps[i].on = ps[i].x > 3",
        ] {
            let program = format!("{header}for i in range(n) {{\n    {body}\n}}");
            let kernels = loop_kernels(&program, &[ps, total, n]).unwrap();
            assert!(compile(&kernels).is_ok(), "{body}");
        }
        for body in [
            "push(ps, P { x: 1, on: true })",
            "ps[0] = ps[1]",
            "let q = ps[0]",
            "total = total + first(ps)",
            "for p in ps {\n        let q = p\n    }",
            "for p in ps {\n        p = ps[0]\n    }",
            "for p in ps {\n        total = total + weigh(p)\n    }",
            "total = total + weigh(ps[0])",
            "total = total + ps[0].nope",
            "ps[0].x = true",
            "for p in ps {\n        p.on = 1\n    }",
            "total = total + len(ps.pop())",
            "ps = ps",
        ] {
            let program = format!("{header}for i in range(n) {{\n    {body}\n}}");
            assert!(
                loop_kernels(&program, &[ps, total, n]).is_err(),
                "{body} must be refused"
            );
        }
        let both =
            format!("{header}for i in range(n) {{\n    total = total + ps[0].x + qs[0].x\n}}");
        assert!(loop_kernels(&both, &[ps, qs, total, n]).is_err());
    }

    #[test]
    fn lists_of_lists_lower_for_reading_and_refuse_every_write() {
        let rows = ("rows", Kind::List(Elem::List));
        let total = ("total", Kind::Num);
        let n = ("n", Kind::Num);
        let read = "for i in range(len(rows)) {\n    let row = rows[i]\n    for x in row {\n        total = total + x + row[0] + rows[i][len(row) - 1]\n    }\n}";
        assert!(loop_kernels(read, &[rows, total]).is_ok());
        let helpers = "fn first(xs: list<number>) -> number {\n    return xs[0]\n}\n";
        for body in [
            "push(rows, n)",
            "rows[0] = n",
            "let row = rows[0]\n    row[0] = n",
            "let row = rows[0]\n    push(row, n)",
            "rows[0][0] = n",
            "for row in rows {\n        total = total + 1\n    }",
            "let row = rows[0]\n    total = total + first(row)",
            "total = total + first(rows[0])",
            "let row = rows[0]\n    row = rows[1]",
        ] {
            let program = format!("{helpers}for i in range(n) {{\n    {body}\n}}");
            assert!(
                loop_kernels(&program, &[rows, total, n]).is_err(),
                "{body} must be refused"
            );
        }
    }

    fn unchecked(program: &str) -> usize {
        let program = format!("struct P {{\n    x: number,\n}}\n{program}");
        let kinds = [
            ("start", Kind::Num),
            ("end", Kind::Num),
            ("total", Kind::Num),
            ("xs", Kind::List(Elem::Num)),
            ("ys", Kind::List(Elem::Num)),
            ("rows", Kind::List(Elem::List)),
            ("ps", Kind::List(Elem::Struct(0))),
        ];
        let kernels = loop_kernels(&program, &kinds).unwrap();
        format!("{:?}", kernels[0].body).matches("None").count()
    }

    #[test]
    fn a_range_checks_its_lists_once_unless_the_loop_could_leave_them() {
        for (body, expected) in [
            ("total = total + xs[i]", 1),
            ("xs[i] = ys[i] + xs[i]", 3),
            ("ps[i].x = ps[i].x + 1", 2),
            ("total = total + rows[i][0]", 1),
            ("total = total + xs[i] + xs[i * 2]", 1),
            ("push(ys, xs[i])", 1),
            ("push(xs, xs[i])", 0),
            ("total = total + xs[i]\n    i = i + 1", 0),
            ("let i = i + 1\n    total = total + xs[i]", 0),
            ("let row = rows[0]\n    total = total + row[i]", 0),
            (
                "for j in range(2) {\n        total = total + xs[i]\n    }",
                0,
            ),
            (
                "for j in range(2) {\n        total = total + xs[j]\n    }",
                1,
            ),
            (
                "while total < 9 {\n        total = total + xs[i] + 1\n    }",
                0,
            ),
            ("total = total + xs[start]", 0),
            ("total = total + xs[i + 1] - xs[i - 2] + xs[i]", 3),
            ("total = total + xs[i + 0.5] + xs[1 - i] + xs[i + start]", 0),
        ] {
            let program = format!("for i in range(start, end) {{\n    {body}\n}}");
            assert_eq!(unchecked(&program), expected, "{body}");
        }
    }

    #[test]
    fn a_while_loop_that_counts_up_checks_its_lists_once() {
        let summing = "total = total + xs[start]";
        for (condition, body, expected) in [
            ("start < len(xs)", "start = start + 1", 1),
            ("start <= end", "start = start + 3", 1),
            ("start < 9 && total < 5", "start = start + end", 1),
            ("total < 5 && start < end", "start = start + 1", 1),
            ("start < end || total < 5", "start = start + 1", 0),
            ("start > end", "start = start + 1", 0),
            ("start != end", "start = start + 1", 0),
            ("start < end", "start = start - 1", 0),
            ("start < end", "start = start * 2", 0),
            ("start < end", "start = start + start", 0),
            ("start < end", "start = end + 1", 0),
            ("start < end", "start = start + 1\n    total = total + 1", 0),
            ("start < end", "start = start + 1\n    start = start + 1", 0),
            ("start < end", "end = end + 1\n    start = start + 1", 0),
            ("start < end", "let step = 1\n    start = start + step", 0),
            ("start < len(ys)", "push(ys, 1)\n    start = start + 1", 0),
            ("start < end", "push(xs, 1)\n    start = start + 1", 0),
            (
                "start < end",
                "if total > 5 {\n        start = start + 1\n    }",
                0,
            ),
            (
                "start < end",
                "for j in range(2) {\n        total = 1\n    }\n    start = start + 1",
                0,
            ),
        ] {
            let program = format!("while {condition} {{\n    {summing}\n    {body}\n}}");
            assert_eq!(unchecked(&program), expected, "{condition}: {body}");
        }
    }

    #[test]
    fn strings_lower_only_when_built_from_text_and_numbers_and_measured() {
        let total = ("total", Kind::Num);
        let n = ("n", Kind::Num);
        let built = "for i in range(n) {\n    let line = \"a${i}\" + \"b\" + \"${i * 2}c\"\n    line = \"${i}\"\n    total = total + len(line)\n}";
        let kernels = loop_kernels(built, &[total, n]).unwrap();
        assert!(kernels[0].locals.contains(&Kind::Text));
        let helpers = "fn twice(x: number) -> number {\n    return x * 2\n}\n";
        for body in [
            "let line = \"${true}\"",
            "let line = \"a\" + i",
            "let line = \"a\"\n    let copy = line",
            "let line = \"a\"\n    line = 1",
            "let line = \"a\"\n    let more = \"${line}b\"",
            "let line = \"a\"\n    total = total + twice(line)",
            "let line = \"a\"\n    if line == line {\n        total = 1\n    }",
            "let line: string = \"a\"",
            "let line = \"a\"\n    for ch in line {\n        total = total + 1\n    }",
            "let line = \"a\"\n    total = total + line[0]",
            "let line = \"a\"\n    push(line, 1)",
            "let line = \"a\"\n    print(line)",
        ] {
            let program = format!("{helpers}for i in range(n) {{\n    {body}\n}}");
            assert!(
                loop_kernels(&program, &[total, n]).is_err(),
                "{body} must be refused"
            );
        }
        let program = format!(
            "{helpers}fn label(x: number) -> number {{\n    let line = \"${{x}}\"\n    return len(line)\n}}\nfor i in range(n) {{\n    total = total + label(i)\n}}"
        );
        assert!(
            loop_kernels(&program, &[total, n]).is_err(),
            "a string inside a called function must be refused"
        );
    }

    #[test]
    fn lists_of_bools_pushes_and_walks_match_the_interpreter() {
        let program = "fn count(flags: list<bool>) -> number {\n    let n = 0\n    for flag in flags {\n        if flag {\n            n = n + 1\n        }\n    }\n    return n\n}\nfn grow(xs: list<number>, n: number) -> number {\n    for i in range(n) {\n        push(xs, i * 2)\n    }\n    let total = 0\n    for x in xs {\n        total = total + x\n    }\n    return total + len(xs)\n}\nfn mark(flags: list<bool>, n: number) -> number {\n    for i in range(n) {\n        push(flags, i % 3 == 0)\n    }\n    flags[0] = !flags[0]\n    return count(flags) * 100 + len(flags)\n}";
        let bools = |values: &[bool]| Value::list(values.iter().map(|b| Value::Bool(*b)).collect());
        let shown = |values: &[bool]| {
            values
                .iter()
                .map(std::string::ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        };
        for flags in [vec![true, false, true], vec![false], vec![]] {
            let call = format!("count([{}])", shown(&flags));
            let got = native_value(program, "count", vec![bools(&flags)]);
            if flags.is_empty() {
                assert_eq!(got, Some(0.0), "{call}");
                continue;
            }
            assert_eq!(got, Some(interpreted(program, &call)), "{call}");
            let call = format!("mark([{}], 7)", shown(&flags));
            let got = native_value(program, "mark", vec![bools(&flags), Value::Number(7.0)]);
            assert_eq!(got, Some(interpreted(program, &call)), "{call}");
        }
        for (start, n) in [(vec![], 5.0), (vec![1.0, 2.0], 0.0), (vec![3.0], 100.0)] {
            let list = Value::list(start.iter().map(|n| Value::Number(*n)).collect());
            let shown = start
                .iter()
                .map(std::string::ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            let call = format!("grow([{shown}], {n})");
            let got = native_value(program, "grow", vec![list.clone(), Value::Number(n)]);
            assert_eq!(got, Some(interpreted(program, &call)), "{call}");
            let Value::List(items) = list else {
                unreachable!()
            };
            assert_eq!(items.borrow().len(), start.len() + n as usize, "{call}");
        }
        let empty = Value::list(Vec::new());
        assert_eq!(
            native_value(program, "mark", vec![empty.clone(), Value::Number(4.0)]),
            Some(interpreted(program, "mark([], 4)"))
        );
        let Value::List(items) = empty else {
            unreachable!()
        };
        assert!(matches!(&*items.borrow(), crate::value::List::Bools(flags) if flags.len() == 4));
    }

    #[test]
    fn returned_structs_match_the_interpreter() {
        let program = "struct Point {\n    x: number,\n    y: number,\n}\nfn escape(n: number) -> Point {\n    return Point { y: n, x: n + 1 }\n}\nfn swapped(n: number) -> Point {\n    return Point { x: n, y: -n }\n}";
        for (root, argument) in [("escape", 3.0), ("escape", -7.5), ("swapped", 4.0)] {
            let got = native_struct(program, root, &[argument], 2);
            let want = interpreted_values(program, &format!("{root}({argument})"));
            assert_eq!(got, want, "{root}({argument})");
        }
    }

    #[test]
    fn structs_cross_call_boundaries_match_the_interpreter() {
        let program = "struct Point {\n    x: number,\n    y: number,\n}\nfn make(x: number, y: number) -> Point {\n    return Point { x: x, y: y }\n}\nfn area(p: Point) -> number {\n    return p.x * p.y\n}\nfn work(n: number) -> number {\n    let point = make(3, 4)\n    let total = 0\n    let i = 0\n    while i < n {\n        total = total + area(point)\n        i = i + 1\n    }\n    return total\n}\nfn via(p: Point) -> number {\n    let q = make(p.x + 1, p.y - 1)\n    return area(q)\n}";
        agree(program, "work", &[1.0]);
        agree(program, "work", &[100.0]);
        agree_struct(program, "via", &[3.0, 5.0], "via(Point { x: 3, y: 5 })");
        agree_struct(program, "via", &[-2.5, 0.0], "via(Point { x: -2.5, y: 0 })");
    }

    #[test]
    fn struct_calls_with_out_of_order_literals_match_the_interpreter() {
        let program = "struct Point {\n    x: number,\n    y: number,\n}\nfn swapped(n: number) -> Point {\n    return Point { y: 100, x: n }\n}\nfn read(p: Point) -> number {\n    return p.x - p.y\n}\nfn both(n: number) -> number {\n    let p = swapped(n)\n    return read(p)\n}";
        agree(program, "both", &[1.0]);
        agree(program, "both", &[250.0]);
    }

    #[test]
    fn flat_struct_kernels_reject_structs_that_escape() {
        let program = "struct Point {\n    x: number,\n    y: number,\n}\nfn take(p: Point) -> number {\n    return p.x\n}\nfn escape(n: number) -> Point {\n    return Point { x: n, y: 1 }\n}\nfn in_list(n: number) -> number {\n    let xs = [Point { x: n, y: 1 }]\n    return xs[0].x\n}\nfn wrong_field(n: number) -> number {\n    let p = Point { x: n, y: 1 }\n    return p.nope\n}\nfn captured(n: number) -> number {\n    let p = Point { x: n, y: 1 }\n    let f = fn() -> number { return p.x }\n    return f()\n}\nfn non_kernel(n: number) -> number {\n    let p = Point { x: n, y: 1 }\n    let sink = fn(q: Point) -> number { return q.x }\n    return sink(p)\n}\nfn wrong_struct(n: number) -> number {\n    let p = Pair { a: n, b: n + 1 }\n    return take(p)\n}\nstruct Pair {\n    a: number,\n    b: number,\n}\nfn aliased(n: number) -> number {\n    let p = Point { x: n, y: 1 }\n    let q = p\n    q.x = 5\n    return p.x\n}\nfn written(p: Point) -> number {\n    p.x = 1\n    return p.x\n}\nfn handed_back(p: Point) -> Point {\n    return p\n}";
        let block = Parser::new(lex(program).unwrap()).parse_program().unwrap();
        let structs = crate::kernel::struct_layouts(&block);
        let sources = sources(program);
        let find = |name: &str| sources.iter().find(|s| s.name == name).cloned();
        for root in [
            "in_list",
            "wrong_field",
            "captured",
            "non_kernel",
            "wrong_struct",
            "aliased",
            "written",
            "handed_back",
        ] {
            assert!(
                group(root, &find, &structs, crate::kernel::Builtins::ALL, &|_| {
                    None
                })
                .is_err(),
                "{root} must be rejected"
            );
        }
        for root in ["take", "escape"] {
            assert!(
                group(root, &find, &structs, crate::kernel::Builtins::ALL, &|_| {
                    None
                })
                .is_ok(),
                "{root} must compile"
            );
        }
        let wrong = "struct Point {\n    x: number,\n    y: number,\n}\nstruct Pair {\n    a: number,\n    b: number,\n}\nfn take(p: Point) -> number {\n    return p.x\n}\nfn wrong(n: number) -> number {\n    let p = Pair { a: n, b: n + 1 }\n    return take(p)\n}\nwrong(1)";
        let block = Parser::new(lex(wrong).unwrap()).parse_program().unwrap();
        let error = Interpreter::new().run_main(&block).unwrap_err();
        assert_eq!(
            error.message,
            "argument 1 of 'take' should be Point, got Pair"
        );
    }
}
