#![allow(clippy::cast_possible_truncation)] // Slots and byte counts are range-checked before these casts.
#![allow(clippy::cast_sign_loss)] // Bool and byte representations are reinterpreted at the VM boundary.
#![allow(clippy::cast_precision_loss)] // Counters become f64 only where the language requires a number.
#![allow(clippy::cast_possible_wrap)] // Indices and bitsets stay within their narrower types by construction.
#![allow(clippy::missing_errors_doc)] // User-facing errors are checked by tests rather than described in rustdoc.
#![allow(clippy::missing_panics_doc)] // The panics are invariant checks inside the VM and compiler.
#![allow(clippy::too_many_lines)] // The VM loop and a few lowering functions are kept whole for their order.
#![allow(clippy::float_cmp)] // Khipu defines exact IEEE comparison; an epsilon would change the language.
#![allow(clippy::needless_pass_by_value)] // Values are passed by value to match the VM's ownership flow.
#![allow(clippy::format_push_string)] // Response and page heads are built with format! step by step.
#![allow(clippy::items_after_statements)] // Local helpers are declared where they are first used.
#![allow(clippy::match_same_arms)] // Arms that look alike bind different values or keep different errors.
#![allow(clippy::similar_names)] // Short names mirror the names on both sides of the IR.
#![allow(clippy::unnecessary_wraps)] // Option and Result are the lowering interfaces even where one side is total.
#![allow(clippy::ref_option)] // The borrowed Option is the shape the field table returns.
#![allow(clippy::assigning_clones)] // Cloning into the new kernel makes the ownership explicit.
#![allow(clippy::many_single_char_names)] // x and y are coordinates in the generated math code.
#![allow(clippy::case_sensitive_file_extension_comparisons)] // .kp is the only extension the loader accepts.
#![allow(clippy::must_use_candidate)] // Internal helpers are called for their effects as well as their results.

pub mod allow;
pub mod api;
mod arguments;
pub mod auth;
mod bigint;
#[cfg(not(target_arch = "wasm32"))]
pub mod build;
#[cfg(not(target_arch = "wasm32"))]
pub mod changes;
pub mod checker;
pub mod cli;
pub mod codes;
pub mod compiler;
pub mod cookie;
pub mod cost;
pub mod csv;
pub mod db;
mod decimal;
mod differ;
pub mod digest;
pub mod edit;
pub mod encoding;
#[cfg(not(target_arch = "wasm32"))]
pub mod ending;
pub mod error;
#[cfg(not(target_arch = "wasm32"))]
pub mod feed;
pub mod files;
pub mod format;
pub mod gc;
pub mod http;
pub mod interpreter;
pub mod interrupt;
#[cfg(not(target_arch = "wasm32"))]
pub mod jit;
pub mod jwt;
#[cfg(unix)]
mod kept;
pub mod kernel;
pub mod lexer;
pub mod library;
pub mod limit;
#[cfg(unix)]
pub mod line;
mod lists;
pub mod log;
pub mod lsp;
pub mod mail;
pub mod map;
#[cfg(not(target_arch = "wasm32"))]
pub mod mcp;
pub mod metrics;
#[cfg(not(target_arch = "wasm32"))]
pub mod mysql;
pub mod names;
pub mod native;
pub mod net;
#[cfg(not(target_arch = "wasm32"))]
pub mod new;
mod number;
pub mod pack;
pub mod package;
pub mod parser;
mod pieces;
mod places;
#[cfg(not(target_arch = "wasm32"))]
pub mod poll;
#[cfg(not(target_arch = "wasm32"))]
pub mod postgres;
pub mod process;
#[cfg(unix)]
pub mod prompt;
pub mod property;
mod ranges;
pub mod record;
mod records;
#[cfg(not(target_arch = "wasm32"))]
pub mod redis;
pub mod regex;
pub mod session;
pub mod shape;
mod snapshot;
#[cfg(not(target_arch = "wasm32"))]
pub mod sqlite;
pub mod stdlib;
#[cfg(not(target_arch = "wasm32"))]
pub mod suite;
pub mod task;
#[cfg(test)]
mod testing;
mod text;
pub mod time;
#[cfg(not(target_arch = "wasm32"))]
pub mod timer;
pub mod value;
pub mod vm;
pub mod wasmgen;
#[cfg(not(target_arch = "wasm32"))]
pub mod watch;
#[cfg(not(target_arch = "wasm32"))]
pub mod web;

pub const STACK_SIZE: usize = 256 * 1024 * 1024;

#[cfg(target_arch = "wasm32")]
mod wasm;
