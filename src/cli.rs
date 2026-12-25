use std::fmt::Write;

pub struct Command {
    pub name: &'static str,
    pub takes: &'static str,
    pub about: &'static str,
    pub flags: &'static [Flag],
    pub words: (usize, usize),
    pub follows: Follows,
    pub more: &'static str,
}

pub struct Flag {
    pub name: &'static str,
    pub value: &'static str,
    pub about: &'static str,
}

#[derive(Clone, Copy)]
pub enum Follows {
    Nothing,
    Programs,
    Files,
    Commands,
    Codes,
    Shells,
}

pub const ANY: usize = usize::MAX;
pub const SHELLS: [&str; 3] = ["zsh", "bash", "fish"];

const ALLOW: Flag = Flag {
    name: "--allow",
    value: "list",
    about: "reach only what is listed, such as net=example.com,file=data or none",
};
const PROGRAM: Flag = Flag {
    name: "-e",
    value: "program",
    about: "run a program written on the command line",
};
const RECORD: Flag = Flag {
    name: "--record",
    value: "file",
    about: "write down what the program is given, for khipu replay",
};
const JSON: Flag = Flag {
    name: "--json",
    value: "",
    about: "print errors as lines of JSON",
};
const HELP: Flag = Flag {
    name: "--help",
    value: "",
    about: "print this, or after a command what it does",
};
const VERSION: Flag = Flag {
    name: "--version",
    value: "",
    about: "print the version",
};
const DRY_RUN: Flag = Flag {
    name: "--dry-run",
    value: "",
    about: "print the change and write nothing",
};

const KINDS: &[Flag] = &[
    Flag {
        name: "--server",
        value: "",
        about: "a web server with two routes and their tests",
    },
    Flag {
        name: "--package",
        value: "",
        about: "code for other projects to import",
    },
];

pub const FLAGS: &[Flag] = &[PROGRAM, ALLOW, RECORD, JSON, HELP, VERSION];

pub const COMMANDS: &[Command] = &[
    Command {
        name: "run",
        takes: "[--allow <list>] [--record <file>] [arguments]",
        about: "run the main file of the project",
        flags: &[ALLOW, RECORD],
        words: (0, ANY),
        follows: Follows::Files,
        more: "The project is the nearest folder above with a khipu.json, which names the main file.\nThe arguments are what Process.args() gives the program. To run one file: khipu main.kp",
    },
    Command {
        name: "test",
        takes: "[--only <text>] [--slowest] [--jobs <number>] [--update] [--record <folder>] [<file.kp> or <folder>]...",
        about: "run the tests, examples and contracts of the project or of files",
        flags: &[
            Flag {
                name: "--only",
                value: "text",
                about: "run only the tests and functions with this in their name",
            },
            Flag {
                name: "--slowest",
                value: "",
                about: "list the ten slowest tests at the end",
            },
            Flag {
                name: "--jobs",
                value: "number",
                about: "how many files are tested at once",
            },
            Flag {
                name: "--update",
                value: "",
                about: "write the snapshots that are new or differ",
            },
            Flag {
                name: "--record",
                value: "folder",
                about: "run a failed test again until it fails, and keep a recording of it",
            },
            ALLOW,
        ],
        words: (0, ANY),
        follows: Follows::Programs,
        more: "Without a file it tests every file of the project, several at a time.\nFunctions with contracts are also called with random arguments, and what a function says\nit costs is measured.",
    },
    Command {
        name: "check",
        takes: "<file.kp>...",
        about: "find mistakes without running anything",
        flags: &[],
        words: (1, ANY),
        follows: Follows::Programs,
        more: "Prints every type error and, for every hole, what fits there.",
    },
    Command {
        name: "fmt",
        takes: "[--check] <file.kp>...",
        about: "give files the one standard layout",
        flags: &[Flag {
            name: "--check",
            value: "",
            about: "change nothing, only say which files are not formatted",
        }],
        words: (1, ANY),
        follows: Follows::Programs,
        more: "",
    },
    Command {
        name: "api",
        takes: "[file.kp] [name]",
        about: "print signatures of the standard library or of a file",
        flags: &[],
        words: (0, 2),
        follows: Follows::Programs,
        more: "For example: khipu api Json, khipu api main.kp, khipu api main.kp area",
    },
    Command {
        name: "explain",
        takes: "[code]",
        about: "say what an error code means, or list them all",
        flags: &[],
        words: (0, 1),
        follows: Follows::Codes,
        more: "For example: khipu explain K201",
    },
    Command {
        name: "new",
        takes: "[--server|--package] <name>",
        about: "start a project in a folder of its own",
        flags: KINDS,
        words: (1, 1),
        follows: Follows::Nothing,
        more: "Makes the folder with a khipu.json, a main.kp with a test, and a .gitignore.\nWithout an option it is a program that prints a line.",
    },
    Command {
        name: "init",
        takes: "[--server|--package]",
        about: "start a project in this folder",
        flags: KINDS,
        words: (0, 0),
        follows: Follows::Nothing,
        more: "Writes a khipu.json, a main.kp and a .gitignore, and leaves files that exist alone.",
    },
    Command {
        name: "add",
        takes: "<name> <git url[#tag] or path:folder>",
        about: "add a package to the project",
        flags: &[],
        words: (2, 2),
        follows: Follows::Nothing,
        more: "For example: khipu add colors https://example.com/colors.git#v1",
    },
    Command {
        name: "remove",
        takes: "<name>",
        about: "take a package out of the project",
        flags: &[],
        words: (1, 1),
        follows: Follows::Nothing,
        more: "",
    },
    Command {
        name: "install",
        takes: "",
        about: "fetch the packages khipu.json names",
        flags: &[],
        words: (0, 0),
        follows: Follows::Nothing,
        more: "",
    },
    Command {
        name: "rename",
        takes: "[--dry-run] <name> <new name>",
        about: "rename a function, variable, type or field everywhere",
        flags: &[DRY_RUN],
        words: (2, 2),
        follows: Follows::Nothing,
        more: "A name is area, Point.x, shapes.kp:area or, for one inside a function, shapes.kp:12:total",
    },
    Command {
        name: "move",
        takes: "[--dry-run] <name>... <file.kp>",
        about: "move what a file declares to another file",
        flags: &[DRY_RUN],
        words: (2, ANY),
        follows: Follows::Programs,
        more: "Imports are changed wherever they need to be. For example: khipu move area scale lib/sizes.kp",
    },
    Command {
        name: "extract",
        takes: "[--dry-run] <file.kp>:<first line>-<last line> <new name>",
        about: "make a function of some lines of a file",
        flags: &[DRY_RUN],
        words: (2, 2),
        follows: Follows::Programs,
        more: "For example: khipu extract main.kp:12-18 add_up",
    },
    Command {
        name: "replay",
        takes: "<recording>",
        about: "run a recorded program again exactly as it ran",
        flags: &[],
        words: (1, 1),
        follows: Follows::Files,
        more: "A recording is made with: khipu --record run.tape main.kp",
    },
    Command {
        name: "watch",
        takes: "[--allow <list>] <file.kp, run, test or check> ...",
        about: "run, test or check again whenever a file changes",
        flags: &[ALLOW],
        words: (1, ANY),
        follows: Follows::Programs,
        more: "For example: khipu watch main.kp, khipu watch run, khipu watch test main.kp\nIt looks at the files, all they import and what khipu.json lists in files. A server\nfinishes its requests before the new one starts, and goes on when the change has a mistake.",
    },
    Command {
        name: "build",
        takes: "[file.kp] [-o app] [--target khipu]",
        about: "make one executable file out of a program",
        flags: &[
            Flag {
                name: "-o",
                value: "app",
                about: "the file to write, named after the program when left out",
            },
            Flag {
                name: "--target",
                value: "khipu",
                about: "a khipu of another system, to build for that one",
            },
        ],
        words: (0, 1),
        follows: Follows::Programs,
        more: "Without a file it builds the project. What the program imports goes in, and the files and\nfolders that khipu.json lists in files. Its arguments all go to the program.",
    },
    Command {
        name: "web",
        takes: "<file.kp> [-o page.html]",
        about: "turn a program into one web page",
        flags: &[Flag {
            name: "-o",
            value: "page.html",
            about: "the file to write, beside the program when left out",
        }],
        words: (1, 1),
        follows: Follows::Programs,
        more: "",
    },
    Command {
        name: "lsp",
        takes: "",
        about: "serve editors over the language server protocol",
        flags: &[],
        words: (0, 0),
        follows: Follows::Nothing,
        more: "An editor starts it itself and speaks to it on standard input and output.",
    },
    Command {
        name: "mcp",
        takes: "",
        about: "serve the commands to other programs",
        flags: &[],
        words: (0, 0),
        follows: Follows::Nothing,
        more: "A client of the Model Context Protocol starts it itself and speaks to it on standard\ninput and output.",
    },
    Command {
        name: "completions",
        takes: "<zsh|bash|fish>",
        about: "print a script that completes commands in a shell",
        flags: &[],
        words: (1, 1),
        follows: Follows::Shells,
        more: "zsh:   add to ~/.zshrc, after compinit:  source <(khipu completions zsh)\nbash:  add to ~/.bashrc:                 eval \"$(khipu completions bash)\"\nfish:  khipu completions fish > ~/.config/fish/completions/khipu.fish",
    },
    Command {
        name: "help",
        takes: "[command]",
        about: "say what a command does",
        flags: &[],
        words: (0, 1),
        follows: Follows::Commands,
        more: "",
    },
];

pub fn find(name: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|command| command.name == name)
}

impl Command {
    fn line(&self) -> String {
        format!("khipu {} {}", self.name, self.takes)
            .trim_end()
            .to_string()
    }

    #[must_use]
    pub fn usage(&self) -> String {
        format!("usage: {}", self.line())
    }

    #[must_use]
    pub fn help(&self) -> String {
        let mut out = format!("{}\n\n{}\n", self.usage(), sentence(self.about));
        if !self.flags.is_empty() {
            out.push('\n');
            out.push_str(&flags(self.flags));
        }
        if !self.more.is_empty() {
            let _ = write!(out, "\n{}\n", self.more);
        }
        out
    }

    #[must_use]
    pub fn passes_on(&self) -> bool {
        matches!(self.name, "run" | "watch")
    }

    pub fn check(&self, words: &[String]) -> Result<(), String> {
        if self.passes_on() && words.len() >= self.words.0 {
            return Ok(());
        }
        let mut count = 0;
        let mut words = words.iter();
        while let Some(word) = words.next() {
            if !word.starts_with('-') || word == "-" {
                count += 1;
                continue;
            }
            let Some(flag) = self.flags.iter().find(|flag| flag.name == word) else {
                let known = self.flags.iter().map(|flag| flag.name);
                let hint = closest(word, known)
                    .map_or_else(|| self.usage(), |name| format!("did you mean '{name}'?"));
                return Err(format!(
                    "khipu {} has no option '{word}'; {hint}",
                    self.name
                ));
            };
            if !flag.value.is_empty() && words.next().is_none() {
                return Err(self.usage());
            }
        }
        if count < self.words.0 || count > self.words.1 {
            return Err(self.usage());
        }
        Ok(())
    }
}

pub fn usage(name: &str) -> String {
    find(name).map_or_else(overview, Command::usage)
}

fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|letter| letter.to_ascii_uppercase());
    first.into_iter().chain(letters).chain(['.']).collect()
}

fn columns(rows: &[(String, &str)]) -> String {
    let width = rows.iter().map(|(left, _)| left.len()).max().unwrap_or(0);
    rows.iter().fold(String::new(), |mut out, (left, right)| {
        let _ = writeln!(out, "  {left:width$}  {right}");
        out
    })
}

fn flags(flags: &[Flag]) -> String {
    let rows: Vec<_> = flags
        .iter()
        .map(|flag| {
            let shown = match (flag.name, flag.value) {
                ("--help", _) => "-h, --help".to_string(),
                ("--version", _) => "-V, --version".to_string(),
                (name, "") => name.to_string(),
                (name, value) => format!("{name} <{value}>"),
            };
            (shown, flag.about)
        })
        .collect();
    columns(&rows)
}

#[must_use]
pub fn version() -> String {
    format!("khipu {}", env!("CARGO_PKG_VERSION"))
}

#[must_use]
pub fn overview() -> String {
    let commands: Vec<_> = COMMANDS
        .iter()
        .map(|command| (command.name.to_string(), command.about))
        .collect();
    format!(
        "{}

usage: khipu [options] <file.kp> [arguments]   run a program
       khipu [options] - [arguments]           run one from standard input
       khipu <command> ...                     do one of the things below
       khipu                                   open the prompt

commands:
{}
options:
{}
khipu help <command> says more about a command. Every command exits with 0 when all went
well, 1 when a program or a file has a mistake, and 2 when the command line has one.
",
        version(),
        columns(&commands),
        flags(FLAGS)
    )
}

pub fn unknown(word: &str) -> String {
    let (kind, hint) = if word.starts_with('-') {
        ("option", closest(word, FLAGS.iter().map(|flag| flag.name)))
    } else {
        (
            "command or file",
            closest(word, COMMANDS.iter().map(|command| command.name)),
        )
    };
    match hint {
        Some(name) => format!("no {kind} '{word}'; did you mean '{name}'?"),
        None => format!("no {kind} '{word}'; khipu --help lists what there is"),
    }
}

pub fn closest<'a>(word: &str, names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    names
        .map(|name| (distance(word, name), name))
        .filter(|(far, name)| *far <= (name.len() / 3).max(1))
        .min_by_key(|(far, _)| *far)
        .map(|(_, name)| name)
}

fn distance(from: &str, to: &str) -> usize {
    let (from, to): (Vec<char>, Vec<char>) = (from.chars().collect(), to.chars().collect());
    if from.len().abs_diff(to.len()) > to.len() {
        return usize::MAX;
    }
    let mut before: Vec<usize> = Vec::new();
    let mut last: Vec<usize> = (0..=to.len()).collect();
    for i in 1..=from.len() {
        let mut row = vec![i];
        for j in 1..=to.len() {
            let changed = last[j - 1] + usize::from(from[i - 1] != to[j - 1]);
            let mut best = changed.min(last[j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && from[i - 1] == to[j - 2] && from[i - 2] == to[j - 1] {
                best = best.min(before[j - 2] + 1);
            }
            row.push(best);
        }
        before = std::mem::replace(&mut last, row);
    }
    last[to.len()]
}

pub fn completions(shell: &str) -> Result<String, String> {
    match shell {
        "zsh" => Ok(zsh()),
        "bash" => Ok(bash()),
        "fish" => Ok(fish()),
        _ => Err(format!(
            "no completions for '{shell}'; there are some for {}",
            SHELLS.join(", ")
        )),
    }
}

fn choices(follows: Follows) -> Vec<String> {
    match follows {
        Follows::Commands => COMMANDS.iter().map(|one| one.name.to_string()).collect(),
        Follows::Codes => crate::codes::sections()
            .iter()
            .map(|section| section.code.to_string())
            .collect(),
        Follows::Shells => SHELLS.map(String::from).to_vec(),
        Follows::Nothing | Follows::Programs | Follows::Files => Vec::new(),
    }
}

fn zsh() -> String {
    let flags = |flags: &[Flag]| {
        flags.iter().fold(String::new(), |mut out, flag| {
            let _ = write!(out, " '{}[{}]", flag.name, flag.about);
            if !flag.value.is_empty() {
                let _ = write!(out, ":{}:_files", flag.value);
            }
            out.push('\'');
            out
        })
    };
    let mut out = "#compdef khipu\n\n_khipu() {\n    local -a commands=(\n".to_string();
    for command in COMMANDS {
        let _ = writeln!(out, "        '{}:{}'", command.name, command.about);
    }
    let _ = write!(
        out,
        "    )
    if (( CURRENT == 2 )); then
        _describe command commands
        _arguments{} '*:program:_files -g \"*.kp\"'
        return
    fi
    shift words
    (( CURRENT-- ))
    case $words[1] in
",
        flags(FLAGS)
    );
    for command in COMMANDS {
        let rest = match command.follows {
            Follows::Nothing => String::new(),
            Follows::Programs => " '*:program:_files -g \"*.kp\"'".to_string(),
            Follows::Files => " '*:file:_files'".to_string(),
            other => format!(" '1:choice:({})'", choices(other).join(" ")),
        };
        let _ = writeln!(
            out,
            "        {}) _arguments{}{rest} ;;",
            command.name,
            flags(command.flags)
        );
    }
    out.push_str(
        "        *) _files ;;
    esac
}

if [[ $funcstack[1] == _khipu ]]; then
    _khipu \"$@\"
else
    compdef _khipu khipu
fi
",
    );
    out
}

fn bash() -> String {
    let names = |flags: &[Flag]| flags.iter().map(|flag| flag.name.to_string()).collect();
    let line = |mut words: Vec<String>, flags: Vec<String>, follows: Follows| {
        words.extend(flags);
        let files = match follows {
            Follows::Programs => " files='!*.kp'",
            Follows::Files => " files='!*'",
            _ => "",
        };
        format!("words=$'{}'{files}", words.join("\\n"))
    };
    let mut out = format!(
        "_khipu() {{
    local IFS=$'\\n' word=\"${{COMP_WORDS[COMP_CWORD]}}\" words='' files=''
    if [ \"$COMP_CWORD\" -eq 1 ]; then
        {}
    else
        case \"${{COMP_WORDS[1]}}\" in
",
        line(choices(Follows::Commands), names(FLAGS), Follows::Programs)
    );
    for command in COMMANDS {
        let _ = writeln!(
            out,
            "            {}) {} ;;",
            command.name,
            line(
                choices(command.follows),
                names(command.flags),
                command.follows
            )
        );
    }
    out.push_str(
        "            *) files='!*' ;;
        esac
    fi
    COMPREPLY=($(compgen -W \"$words\" -- \"$word\"))
    if [ -n \"$files\" ]; then
        COMPREPLY+=($(compgen -d -- \"$word\") $(compgen -f -X \"$files\" -- \"$word\"))
    fi
}
complete -o filenames -F _khipu khipu
",
    );
    out
}

fn fish() -> String {
    let flags = |out: &mut String, when: &str, flags: &[Flag]| {
        for flag in flags {
            let name = flag.name.trim_start_matches('-');
            let kind = if flag.name.starts_with("--") {
                'l'
            } else {
                's'
            };
            let value = if flag.value.is_empty() { "" } else { " -rF" };
            let _ = writeln!(
                out,
                "complete -c khipu -n '{when}' -{kind} {name}{value} -d '{}'",
                flag.about
            );
        }
    };
    let programs = "-k -a '(__fish_complete_suffix .kp)'";
    let mut out = "complete -c khipu -f\n".to_string();
    let first = "__fish_use_subcommand";
    let _ = writeln!(out, "complete -c khipu -n {first} {programs}");
    flags(&mut out, first, FLAGS);
    for command in COMMANDS {
        let _ = writeln!(
            out,
            "complete -c khipu -n {first} -a {} -d '{}'",
            command.name, command.about
        );
    }
    for command in COMMANDS {
        let when = format!("__fish_seen_subcommand_from {}", command.name);
        flags(&mut out, &when, command.flags);
        let rest = match command.follows {
            Follows::Nothing => continue,
            Follows::Programs => programs.to_string(),
            Follows::Files => "-F".to_string(),
            other => format!("-a '{}'", choices(other).join(" ")),
        };
        let _ = writeln!(out, "complete -c khipu -n '{when}' {rest}");
    }
    out
}

#[cfg(test)]
mod tests;
