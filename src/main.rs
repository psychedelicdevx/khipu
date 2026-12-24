use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process;
use std::thread;

use khipu::checker::Files;
use khipu::error::{self, Error};
use khipu::interpreter::{Interpreter, Value};
use khipu::parser::Parser;
use khipu::{cli, format, lsp, parser};
use serde_json::json;

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    let first_file = args
        .iter()
        .position(|arg| arg.ends_with(".kp"))
        .unwrap_or(args.len());
    if let Some(at) = args[..first_file].iter().position(|arg| arg == "--json") {
        args.remove(at);
        error::set_json(true);
    }
    let shown = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        let reader_gone = panic.payload_as_str().is_some_and(|message| {
            message.starts_with("failed printing to stdout") && message.contains("Broken pipe")
        });
        if reader_gone {
            process::exit(141);
        }
        shown(panic);
        process::exit(1);
    }));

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
            #[cfg(not(target_arch = "wasm32"))]
            Some("test") => process::exit(khipu::suite::run(&args[2..])),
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
            Some("rename" | "move" | "extract") => edit(&args[1..]),
            #[cfg(not(target_arch = "wasm32"))]
            Some(word @ ("init" | "add" | "remove" | "install")) => {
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
            Some(path) => run_file(path, &args[2..], record.as_deref()),
            None => repl(),
        })
        .expect("could not start the interpreter thread");

    if khipu.join().is_err() {
        process::exit(1);
    }
}

const NO_LIST: &str = "--allow needs a list, such as net=example.com,file=data";

fn understand(args: &mut Vec<String>) {
    let command = args.get(1).and_then(|word| cli::find(word));
    if command.is_some_and(|command| command.name != "run") {
        let given = args.len();
        args.retain(|word| word != "--json");
        error::set_json(error::json() || args.len() < given);
    }
    let Some(word) = args.get(1) else { return };
    let rest = &args[2..];
    match word.as_str() {
        "--help" | "-h" => help(None),
        "--version" | "-V" => println!("{}", cli::version()),
        _ => {
            if let Some(command) = command {
                if rest.first().is_some_and(|word| word == "--part") {
                    return;
                }
                let own = if word == "run" {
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
        match args.get(1).map(String::as_str) {
            Some("test") if at == 2 => {
                while let Some(found) = args.iter().position(|word| word == "--allow") {
                    args.remove(found);
                    if args.len() == found {
                        return Err(NO_LIST.to_string());
                    }
                    lists.push(args.remove(found));
                }
                break;
            }
            Some("run") => {}
            _ if at == 2 => break,
            _ => {}
        }
        while let Some(flag @ ("--allow" | "--record")) = args.get(at).map(String::as_str) {
            let allow = flag == "--allow";
            if args.len() == at + 1 {
                return Err(if allow {
                    NO_LIST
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
        return Err(
            "--record goes with a file to run, with khipu run, or after khipu test".to_string(),
        );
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
    let recorded = khipu::record::load(&args[0]).unwrap_or_else(|message| {
        complain(&message);
        process::exit(1);
    });
    match recorded.test {
        #[cfg(not(target_arch = "wasm32"))]
        Some(test) => process::exit(khipu::suite::replay(&recorded, test)),
        _ => run_program(&recorded.path, &recorded.source),
    }
}

fn run_file(path: &str, program_args: &[String], record: Option<&str>) {
    let source = read(path);
    if let Some(Err(message)) = record.map(|place| khipu::record::start(place, path, &source, None))
    {
        complain(&message);
        process::exit(1);
    }
    khipu::stdlib::set_args(program_args.to_vec());
    run_program(path, &source);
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
    for warning in left.warnings("the program") {
        eprintln!("{warning}");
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
        let source = read(path);
        let mut interpreter = Interpreter::beside(Files::of(Path::new(path)));
        let checked =
            Parser::parse(&source).and_then(|program| interpreter.check_and_compile(&program));
        if let Err(error) = checked {
            failed = true;
            eprintln!("{}", error.report(path, &source));
            for error in &interpreter.checker.more {
                eprintln!("{}", error.report(path, &source));
            }
        }
        for hole in &interpreter.checker.holes {
            eprintln!("{}", hole.report(path, &source));
        }
    }
    if failed {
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
