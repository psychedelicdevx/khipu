use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process;
use std::sync::Arc;
use std::thread;

use khipu::checker::Files;
use khipu::error::{self, Error};
use khipu::interpreter::{Interpreter, Value};
use khipu::parser::{Expr, Parser, Stmt};
use khipu::property::{Cost, Measured, Outcome};
use khipu::{cli, format, lexer, lsp, parser, property};
use serde_json::json;

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    let shown = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        #[cfg(unix)]
        khipu::line::restore();
        let reader_gone = panic.payload_as_str().is_some_and(|message| {
            message.starts_with("failed printing to stdout") && message.contains("Broken pipe")
        });
        if reader_gone {
            process::exit(141);
        }
        shown(panic);
        process::exit(1);
    }));

    let packed = khipu::build::carried().unwrap_or_else(|message| {
        complain(&message);
        process::exit(1);
    });
    if let Some(packed) = packed {
        return run_packed(packed);
    }

    let mut args: Vec<String> = std::env::args().collect();
    let record = take_started(&mut args).unwrap_or_else(|message| misused(&message));
    understand(&mut args);

    let khipu = thread::Builder::new()
        .stack_size(khipu::STACK_SIZE)
        .spawn(move || match args.get(1).map(String::as_str) {
            Some("help") => help(args.get(2)),
            Some("completions") => match cli::completions(&args[2]) {
                Ok(script) => print!("{script}"),
                Err(message) => misused(&message),
            },
            Some("fmt") => format_files(&args[2..]),
            Some("test") => test_files(&args[2..]),
            Some("check") => check_files(&args[2..]),
            Some("api") => api(&args[2..]),
            Some("explain") => explain(&args[2..]),
            Some("replay") => replay(&args[2..]),
            Some("lsp") => lsp::serve(),
            Some("mcp") => {
                if let Err(error) = khipu::mcp::serve() {
                    complain(&error.to_string());
                    process::exit(1);
                }
            }
            Some("build") => build(&args[2..]),
            Some("watch") => {
                if let Err(message) = khipu::watch::start(&args[2..]) {
                    complain(&message);
                    process::exit(1);
                }
            }
            Some("rename" | "move" | "extract") => edit(&args[1..]),
            Some("new" | "init") => {
                let cwd = std::env::current_dir().unwrap_or_default();
                match khipu::new::command(&args[2..], &cwd) {
                    Ok(made) => println!("{made}"),
                    Err(message) => {
                        complain(&message);
                        process::exit(1);
                    }
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Some(word @ ("add" | "remove" | "install")) => {
                let cwd = std::env::current_dir().unwrap_or_default();
                let mut words = vec![word.to_string()];
                words.extend_from_slice(&args[2..]);
                if let Err(message) = khipu::package::command(&words, &cwd) {
                    complain(&message);
                    process::exit(1);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Some("web") => {
                let (path, output) = match &args[2..] {
                    [path, flag, output] | [flag, output, path] if flag == "-o" => {
                        (path, Some(Path::new(output)))
                    }
                    rest => (&rest[0], None),
                };
                match khipu::web::build(Path::new(path), output) {
                    Ok(page) => println!("wrote {}", page.display()),
                    Err(khipu::web::Failure::Program(error, source)) => {
                        eprintln!("{}", error.report(path, &source));
                        process::exit(1);
                    }
                    Err(khipu::web::Failure::Other(message)) => {
                        complain(&message);
                        process::exit(1);
                    }
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Some("run") => {
                let cwd = std::env::current_dir().unwrap_or_default();
                match khipu::package::main_file(&cwd) {
                    Ok(main) => {
                        run_file(&main.display().to_string(), &args[2..], record.as_deref())
                    }
                    Err(message) => {
                        complain(&message);
                        process::exit(1);
                    }
                }
            }
            Some("-") => match io::read_to_string(io::stdin()) {
                Ok(source) => run_source("-", &source, &args[2..], record.as_deref()),
                Err(reason) => {
                    complain(&format!("could not read the program: {reason}"));
                    process::exit(1);
                }
            },
            Some("-e") => run_source("-e", &args[2], &args[3..], record.as_deref()),
            Some(path) => run_file(path, &args[2..], record.as_deref()),
            #[cfg(unix)]
            None if khipu::line::fits() => {
                if let Err(error) = khipu::prompt::run() {
                    complain(&format!("could not read the terminal: {error}"));
                    process::exit(1);
                }
            }
            None => repl(),
        })
        .expect("could not start the interpreter thread");

    if khipu.join().is_err() {
        process::exit(1);
    }
}

fn run_packed(packed: &'static khipu::pack::Packed) {
    khipu::stdlib::set_args(std::env::args().skip(1).collect());
    let program = thread::Builder::new()
        .stack_size(khipu::STACK_SIZE)
        .spawn(|| run_program(&packed.main, packed.source))
        .expect("could not start the interpreter thread");
    if program.join().is_err() {
        process::exit(1);
    }
}

fn understand(args: &mut Vec<String>) {
    let command = args.get(1).and_then(|word| cli::find(word));
    if command.is_some_and(|command| !command.passes_on()) {
        let given = args.len();
        args.retain(|word| word != "--json");
        error::set_json(error::json() || args.len() < given);
    }
    let Some(word) = args.get(1) else { return };
    let rest = &args[2..];
    match word.as_str() {
        "--help" | "-h" => help(None),
        "--version" | "-V" => println!("{}", cli::version()),
        "-" => return,
        "-e" if rest.is_empty() => misused("-e needs a program, such as 'print(1)'"),
        "-e" => return,
        _ => {
            if let Some(command) = command {
                let own = if command.passes_on() {
                    rest.len().min(1)
                } else {
                    rest.len()
                };
                if rest[..own]
                    .iter()
                    .any(|word| word == "--help" || word == "-h")
                {
                    help(Some(word));
                    process::exit(0);
                }
                if let Err(message) = command.check(rest) {
                    misused(&message);
                }
            } else if word.starts_with('-')
                || !(word.ends_with(".kp") || word.contains('/') || Path::new(word).exists())
            {
                misused(&cli::unknown(word));
            }
            return;
        }
    }
    process::exit(0);
}

fn help(word: Option<&String>) {
    match word {
        None => print!("{}", cli::overview()),
        Some(word) => match cli::find(word) {
            Some(command) => print!("{}", command.help()),
            None => misused(&cli::unknown(word)),
        },
    }
}

fn misused(message: &str) -> ! {
    if message.starts_with("usage: ") {
        eprintln!("{}", error::plain(message));
    } else {
        complain(message);
    }
    process::exit(2);
}

fn take_started(args: &mut Vec<String>) -> Result<Option<String>, String> {
    let mut lists = Vec::new();
    let mut record = None;
    for at in [1, 2] {
        if at == 2
            && !matches!(
                args.get(1).map(String::as_str),
                Some("run" | "test" | "watch")
            )
        {
            break;
        }
        while let Some(flag @ ("--allow" | "--record" | "--json")) =
            args.get(at).map(String::as_str)
        {
            if flag == "--json" {
                args.remove(at);
                error::set_json(true);
                continue;
            }
            let allow = flag == "--allow";
            if args.len() == at + 1 {
                return Err(if allow {
                    "--allow needs a list, such as net=example.com,file=data"
                } else {
                    "--record needs a file to write, such as run.tape"
                }
                .to_string());
            }
            args.remove(at);
            let value = args.remove(at);
            if allow {
                lists.push(value);
            } else {
                record = Some(value);
            }
        }
    }
    if !lists.is_empty() {
        khipu::allow::set(&lists)?;
    }
    let runs = |word: &String| word == "run" || cli::find(word).is_none();
    if record.is_some() && !args.get(1).is_some_and(runs) {
        return Err("--record goes with a file to run, or with khipu run".to_string());
    }
    Ok(record)
}

fn parse(source: &str) -> Result<parser::Block, Error> {
    Parser::parse(source)
}

fn complain(message: &str) {
    if error::json() {
        eprintln!("{}", error::plain(message));
    } else {
        eprintln!("error: {message}");
    }
}

fn read(path: &str) -> String {
    match fs::read_to_string(path) {
        Ok(source) => source,
        Err(reason) => {
            eprintln!(
                "{}",
                error::plain(&format!("could not read {path}: {reason}"))
            );
            process::exit(1);
        }
    }
}

fn edit(words: &[String]) {
    let dry = words.iter().any(|word| word == "--dry-run");
    let words: Vec<String> = words
        .iter()
        .filter(|word| *word != "--dry-run")
        .cloned()
        .collect();
    let done = khipu::edit::plan(&words).and_then(|plan| {
        if !dry {
            plan.write()?;
        }
        Ok(plan)
    });
    match done {
        Ok(plan) => {
            print!("{}", plan.report());
            eprint!("{}", plan.warnings());
        }
        Err(message) => {
            complain(&message);
            process::exit(1);
        }
    }
}

fn replay(args: &[String]) {
    match khipu::record::load(&args[0]) {
        Ok((path, source)) => run_program(&path, &source),
        Err(message) => {
            complain(&message);
            process::exit(1);
        }
    }
}

fn run_file(path: &str, program_args: &[String], record: Option<&str>) {
    run_source(path, &read(path), program_args, record);
}

fn run_source(path: &str, source: &str, program_args: &[String], record: Option<&str>) {
    if let Some(Err(message)) = record.map(|place| khipu::record::start(place, path, source)) {
        complain(&message);
        process::exit(1);
    }
    khipu::stdlib::set_args(program_args.to_vec());
    run_program(path, source);
}

fn run_program(path: &str, source: &str) {
    khipu::task::set_program(path, source);
    let files = Files::of(Path::new(path));
    if let Err(error) =
        parse(source).and_then(|program| Interpreter::beside(files).run_main(&program))
    {
        khipu::record::ending(khipu::task::Unfinished::default());
        khipu::log::catch_up();
        eprintln!("{}", error.report(path, source));
        process::exit(1);
    }
    let left = khipu::task::unfinished(std::time::Duration::from_millis(50));
    let left = khipu::record::ending(left);
    khipu::log::settle(std::time::Duration::from_secs(1));
    warn_of(left, "the program");
}

fn warn_of(left: khipu::task::Unfinished, what: &str) {
    for (names, doing) in [
        (left.waiting, "waiting on a channel"),
        (left.running, "running"),
    ] {
        if names.is_empty() {
            continue;
        }
        let tasks = match names.len() {
            1 => "1 task was".to_string(),
            count => format!("{count} tasks were"),
        };
        let message = format!(
            "{what} ended while {tasks} still {doing}: {}",
            names.join(", ")
        );
        if error::json() {
            eprintln!("{}", json!({ "kind": "warning", "message": message }));
        } else {
            eprintln!("warning: {message}");
        }
    }
}

fn format_files(args: &[String]) {
    let check = args.iter().any(|arg| arg == "--check");
    let paths: Vec<&String> = args.iter().filter(|arg| *arg != "--check").collect();
    let mut failed = false;
    for path in paths {
        let source = read(path);
        let formatted = match format::format(&source) {
            Ok(formatted) => formatted,
            Err(error) => {
                eprintln!("{}", error.report(path, &source));
                failed = true;
                continue;
            }
        };
        if formatted == source {
            continue;
        }
        if check {
            println!("{path} is not formatted");
            failed = true;
        } else if let Err(error) = fs::write(path, formatted) {
            eprintln!("could not write {path}: {error}");
            failed = true;
        } else {
            println!("formatted {path}");
        }
    }
    if failed {
        process::exit(1);
    }
}

fn explain(args: &[String]) {
    let sections = khipu::codes::sections();
    let found = match args {
        [] => {
            for section in &sections {
                if error::json() {
                    println!(
                        "{}",
                        json!({ "code": section.code, "title": section.title })
                    );
                } else {
                    println!("{}  {}", section.code, section.title);
                }
            }
            return;
        }
        [code, ..] => sections
            .iter()
            .find(|section| section.code.eq_ignore_ascii_case(code)),
    };
    let Some(section) = found else {
        complain(&format!(
            "no error code '{}'; run khipu explain for the list",
            args[0]
        ));
        process::exit(1);
    };
    if error::json() {
        println!(
            "{}",
            json!({ "code": section.code, "title": section.title, "text": section.text })
        );
    } else {
        println!("{}", khipu::codes::plain(section));
    }
}

fn api(args: &[String]) {
    let (file, name) = match args {
        [] => (None, None),
        [one] if one.ends_with(".kp") => (Some(one), None),
        [one] => (None, Some(one)),
        [file, name] if file.ends_with(".kp") => (Some(file), Some(name)),
        _ => misused(&cli::usage("api")),
    };
    let mut items = match file {
        Some(path) => {
            let source = read(path);
            match format::format(&source) {
                Ok(formatted) => khipu::api::outline(&formatted),
                Err(error) => {
                    eprintln!("{}", error.report(path, &source));
                    process::exit(1);
                }
            }
        }
        None => khipu::api::BUILTINS
            .iter()
            .map(|&(name, text)| khipu::api::Item {
                name: name.to_string(),
                text: text.to_string(),
            })
            .chain(khipu::api::outline(khipu::stdlib::PRELUDE))
            .collect(),
    };
    if let Some(name) = name {
        let mut names: Vec<&str> = Vec::new();
        for item in &items {
            if !names.contains(&item.name.as_str()) {
                names.push(&item.name);
            }
        }
        if !names.contains(&name.as_str()) {
            let place = file.map_or("the standard library".to_string(), Clone::clone);
            complain(&format!(
                "no '{name}' in {place}; it has {}",
                names.join(", ")
            ));
            process::exit(1);
        }
        items.retain(|item| item.name == *name);
    }
    if error::json() {
        for item in &items {
            println!("{}", json!({ "name": item.name, "text": item.text }));
        }
        return;
    }
    let texts: Vec<&str> = items.iter().map(|item| item.text.as_str()).collect();
    println!("{}", texts.join("\n\n"));
}

fn check_files(paths: &[String]) {
    let mut failed = false;
    for path in paths {
        failed |= !passes(path, &read(path));
    }
    if failed {
        process::exit(1);
    }
}

fn passes(path: &str, source: &str) -> bool {
    let mut interpreter = Interpreter::beside(Files::of(Path::new(path)));
    let checked = Parser::parse(source).and_then(|program| interpreter.check_and_compile(&program));
    if let Err(error) = &checked {
        eprintln!("{}", error.report(path, source));
        for error in &interpreter.checker.more {
            eprintln!("{}", error.report(path, source));
        }
    }
    for hole in &interpreter.checker.holes {
        eprintln!("{}", hole.report(path, source));
    }
    checked.is_ok()
}

fn build(args: &[String]) {
    let cwd = std::env::current_dir().unwrap_or_default();
    let built = khipu::build::Plan::of(args, &cwd).and_then(|plan| {
        read(&plan.main.display().to_string());
        let parts = khipu::pack::parts(&plan.main);
        let mut failed = false;
        for (file, source) in &parts.files {
            failed |= !passes(&error::display(file), source);
        }
        if failed {
            process::exit(1);
        }
        match parts.missing.first() {
            Some(file) => Err(format!("cannot find {}", error::display(file))),
            None => plan.write(&parts),
        }
    });
    match built {
        Ok(wrote) => println!("{wrote}"),
        Err(message) => {
            complain(&message);
            process::exit(1);
        }
    }
}

fn test_failed(
    path: &str,
    title: Option<&str>,
    error: &Error,
    expected: Option<&str>,
    source: &str,
) {
    if error::json() {
        let mut line = json!({ "file": path, "test": title, "passed": false, "error": error.to_json(path, source) });
        if let Some(text) = expected {
            line["expected"] = json!(text);
        }
        println!("{line}");
        return;
    }
    if let Some(title) = title {
        println!("  ✗ {title}");
        eprintln!("{}", error.render(path, source));
        if let Some(text) = expected {
            let pad = " ".repeat(error.line.to_string().len());
            eprintln!("{pad} = the test should fail with {text:?}");
        }
        eprintln!();
    } else {
        eprintln!("{}", error.render(path, source));
    }
}

fn contract_tried(path: &str, name: &str, outcome: &Outcome, source: &str) {
    if error::json() {
        let mut line = json!({ "file": path, "function": name });
        match outcome {
            Outcome::Held(calls) => {
                line["passed"] = json!(true);
                line["calls"] = json!(calls);
            }
            Outcome::Broke { call, error } => {
                line["passed"] = json!(false);
                line["call"] = json!(call);
                line["error"] = error.to_json(path, source);
            }
            Outcome::Needs(needed) => {
                line["passed"] = json!(null);
                line["needs"] = json!(needed);
            }
            Outcome::Skipped(reason) => {
                line["passed"] = json!(null);
                line["skipped"] = json!(reason);
            }
            Outcome::TooLong(call) => {
                line["passed"] = json!(null);
                line["skipped"] = json!("calls run too long to test");
                line["call"] = json!(call);
            }
        }
        println!("{line}");
        return;
    }
    match outcome {
        Outcome::Held(1) => println!("  ✓ {name}: 1 random call"),
        Outcome::Held(calls) => println!("  ✓ {name}: {calls} random calls"),
        Outcome::Broke { call, error } => {
            println!("  ✗ {name}: {call}");
            eprintln!("{}\n", error.render(path, source));
        }
        Outcome::Needs(needed) => println!("  ○ {name}: random calls, which needs {needed}"),
        Outcome::Skipped(reason) => println!("  - {name}: no random calls, {reason}"),
        Outcome::TooLong(call) => {
            println!("  - {name}: calls run too long to test, such as {call}");
        }
    }
}

fn cost_measured(path: &str, cost: &Cost, source: &str) {
    let Cost {
        name,
        text,
        measured,
    } = cost;
    if error::json() {
        let mut line = json!({ "file": path, "function": name, "costs": text });
        match measured {
            Measured::Kept(size) => {
                line["passed"] = json!(true);
                line["largest"] = json!(size);
            }
            Measured::Broke(error) => {
                line["passed"] = json!(false);
                line["error"] = error.to_json(path, source);
            }
            Measured::Skipped(reason) => {
                line["passed"] = json!(null);
                line["skipped"] = json!(reason);
            }
        }
        println!("{line}");
        return;
    }
    match measured {
        Measured::Kept(size) => println!("  ✓ {name}: costs {text}, up to a size of {size}"),
        Measured::Broke(error) => {
            println!("  ✗ {name}: costs {text}");
            eprintln!("{}\n", error.render(path, source));
        }
        Measured::Skipped(reason) => println!("  - {name}: costs not measured, {reason}"),
    }
}

const AFTER_A_TEST: std::time::Duration = std::time::Duration::from_secs(1);
const FOR_THE_KNOWN: std::time::Duration = std::time::Duration::from_millis(50);

fn stopped_it(error: &Error) -> bool {
    error.stage.is_none() && error.needs().is_none()
}

fn verdict(errors: Vec<Error>, fails: Option<&str>, line: usize) -> Option<Error> {
    let Some(text) = fails else {
        return errors.into_iter().next();
    };
    if errors.is_empty() {
        return Some(Error::new(
            line,
            format!("the test should fail with {text:?}, but it ended without an error"),
        ));
    }
    errors
        .into_iter()
        .find(|error| !stopped_it(error) || !error.message.contains(text))
}

fn test_files(paths: &[String]) {
    let json = error::json();
    let (mut passed, mut failed, mut unimplemented) = (0, 0, 0);
    for path in paths {
        let source = read(path);
        let parsed = if source == khipu::stdlib::PRELUDE {
            lexer::lex_prelude(&source).and_then(|tokens| Parser::new(tokens).parse_program())
        } else {
            Parser::parse(&source)
        };
        let program = match parsed {
            Ok(program) => program,
            Err(error) => {
                test_failed(path, None, &error, None, &source);
                failed += 1;
                continue;
            }
        };
        let unwritten = parser::unwritten_functions(&program);
        let whole = program.clone();
        let (tests, setup): (Vec<_>, Vec<_>) = program
            .into_iter()
            .partition(|(_, stmt)| matches!(stmt, Stmt::Test(..)));
        let mut interpreter = Interpreter::beside(Files::of(Path::new(path)));
        khipu::task::keep_failures(khipu::task::next_id());
        khipu::http::skip_serving(true);
        let ran = interpreter.run(&setup);
        khipu::http::skip_serving(false);
        if let Err(error) = ran {
            let error = khipu::task::failures().into_iter().next().unwrap_or(error);
            test_failed(path, None, &error, None, &source);
            failed += 1;
            continue;
        }
        if !json {
            println!("{path}");
        }
        unimplemented += unwritten.len();
        for (line, name) in unwritten {
            if json {
                println!(
                    "{}",
                    json!({ "file": path, "function": name, "line": line, "unimplemented": true })
                );
            } else {
                println!("  ○ {name} is unimplemented");
            }
        }
        let mut endless = std::collections::HashSet::new();
        for (line, stmt) in tests {
            let Stmt::Test(title, fails, body) = stmt else {
                unreachable!()
            };
            let call = Expr::Call(
                Box::new(Expr::Function {
                    name: format!("test {title}"),
                    type_params: Vec::new(),
                    params: Vec::new(),
                    param_types: Vec::new(),
                    defaults: Vec::new(),
                    returns: None,
                    uses: None,
                    costs: None,
                    body: Arc::new(body),
                }),
                Vec::new(),
            );
            let first = khipu::task::next_id();
            let ran = interpreter.run(&vec![(line, Stmt::Expr(call))]);
            let ended = ran.is_ok();
            let mut left = khipu::task::unfinished_since(first, FOR_THE_KNOWN, true);
            if left.running.iter().any(|name| !endless.contains(name)) {
                let rest = AFTER_A_TEST - FOR_THE_KNOWN;
                left = khipu::task::unfinished_since(first, rest, true);
                endless.extend(left.running.iter().cloned());
            }
            let mut errors = khipu::task::failures();
            if let Err(error) = ran
                && (errors.is_empty() || !error.message.starts_with("deadlock:"))
            {
                errors.insert(0, error);
            }
            let any = !errors.is_empty();
            let failure = verdict(errors, fails.as_deref(), line);
            let ended = ended && failure.is_none();
            match failure {
                None if json => {
                    passed += 1;
                    println!("{}", json!({ "file": path, "test": title, "passed": true }));
                }
                None => {
                    passed += 1;
                    println!("  ✓ {title}");
                }
                Some(error) => {
                    if let Some(needed) = error.needs() {
                        if json {
                            println!(
                                "{}",
                                json!({ "file": path, "test": title, "passed": null, "needs": needed })
                            );
                        } else {
                            println!("  ○ {title}, which needs {needed}");
                        }
                        continue;
                    }
                    failed += 1;
                    let expected = fails.as_deref().filter(|_| any && stopped_it(&error));
                    test_failed(path, Some(&title), &error, expected, &source);
                }
            }
            if ended {
                warn_of(left, &format!("the test '{title}'"));
            }
        }
        let contracts = if source == khipu::stdlib::PRELUDE {
            Vec::new()
        } else {
            property::check_contracts(&whole, &mut interpreter)
        };
        for (name, outcome) in contracts {
            match outcome {
                Outcome::Held(_) => passed += 1,
                Outcome::Broke { .. } => failed += 1,
                Outcome::Needs(_) | Outcome::Skipped(_) | Outcome::TooLong(_) => {}
            }
            contract_tried(path, &name, &outcome, &source);
        }
        for cost in property::check_costs(&whole, &mut interpreter) {
            match cost.measured {
                Measured::Kept(_) => passed += 1,
                Measured::Broke(_) => failed += 1,
                Measured::Skipped(_) => {}
            }
            cost_measured(path, &cost, &source);
        }
        for error in khipu::task::failures() {
            failed += 1;
            test_failed(path, None, &error, None, &source);
        }
    }
    khipu::log::settle(std::time::Duration::from_secs(1));
    if json {
        println!(
            "{}",
            json!({ "passed": passed, "failed": failed, "unimplemented": unimplemented })
        );
    } else if unimplemented > 0 {
        println!("\n{passed} passed, {failed} failed, {unimplemented} unimplemented");
    } else {
        println!("\n{passed} passed, {failed} failed");
    }
    if failed > 0 {
        process::exit(1);
    }
}

fn repl() {
    let stdin = io::stdin();
    let mut interpreter = Interpreter::new();
    let mut source = String::new();

    loop {
        print!("{}", if source.is_empty() { "> " } else { "... " });
        let _ = io::stdout().flush();

        let mut line = String::new();
        if stdin.read_line(&mut line).unwrap() == 0 {
            break;
        }
        source.push_str(&line);

        let open = source.matches(['{', '[']).count();
        let close = source.matches(['}', ']']).count();
        if open > close {
            continue;
        }

        interpreter.checker.files.forget();
        match parse(&source).and_then(|program| interpreter.run(&program)) {
            Ok(Some(Value::None) | None) => {}
            Ok(Some(value)) => println!("= {value}"),
            Err(error) => eprintln!("{}", error.render("repl", &source)),
        }
        source.clear();
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {}
