use std::collections::BTreeSet;

use super::{COMMANDS, FLAGS, closest, completions, find, overview, unknown};

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(String::from).collect()
}

#[test]
fn every_command_of_main_is_in_the_table() {
    let main = include_str!("../main.rs");
    let start = main.find(".spawn(move || match").unwrap();
    let end = main.find("None => repl()").unwrap();
    let handled: BTreeSet<&str> = main[start..end]
        .lines()
        .filter(|line| line.trim().starts_with("Some("))
        .filter_map(|line| line.split("=>").next())
        .flat_map(|pattern| pattern.split('"').skip(1).step_by(2))
        .filter(|word| !word.starts_with('-'))
        .collect();
    let listed: BTreeSet<&str> = COMMANDS.iter().map(|command| command.name).collect();
    assert_eq!(handled, listed);
}

#[test]
fn no_text_of_the_table_breaks_a_completion_script() {
    let flags = COMMANDS.iter().flat_map(|command| command.flags);
    let texts = COMMANDS
        .iter()
        .map(|command| command.about)
        .chain(flags.chain(FLAGS).map(|flag| flag.about));
    for text in texts {
        assert!(!text.contains(['\'', ':', '[', ']', '\\']), "{text}");
        assert!(!text.ends_with('.') && text.len() <= 72, "{text}");
    }
    for shell in super::SHELLS {
        let script = completions(shell).unwrap();
        for command in COMMANDS {
            assert!(script.contains(command.name), "{shell}: {}", command.name);
        }
    }
    assert_eq!(
        completions("tcsh").unwrap_err(),
        "no completions for 'tcsh'; there are some for zsh, bash, fish"
    );
}

#[test]
fn a_mistyped_word_gets_a_hint_only_when_one_is_close() {
    for (word, hint) in [
        ("tset", Some("test")),
        ("tests", Some("test")),
        ("chekc", Some("check")),
        ("fmt2", Some("fmt")),
        ("isntall", Some("install")),
        ("banana", None),
        ("x", None),
        ("", None),
    ] {
        let names = COMMANDS.iter().map(|command| command.name);
        assert_eq!(closest(word, names), hint, "{word}");
    }
    assert_eq!(
        unknown("tset"),
        "no command or file 'tset'; did you mean 'test'?"
    );
    assert_eq!(
        unknown("banana"),
        "no command or file 'banana'; khipu --help lists what there is"
    );
    assert_eq!(
        unknown("--versoin"),
        "no option '--versoin'; did you mean '--version'?"
    );
}

#[test]
fn a_command_takes_only_its_own_options_and_enough_words() {
    let check = |name: &str, text: &str| find(name).unwrap().check(&words(text));
    assert_eq!(check("fmt", "--check a.kp b.kp"), Ok(()));
    assert_eq!(check("web", "a.kp -o b.html"), Ok(()));
    assert_eq!(check("run", "--anything goes"), Ok(()));
    for (name, text, message) in [
        ("fmt", "", "usage: khipu fmt [--check] <file.kp>..."),
        (
            "web",
            "a.kp -o",
            "usage: khipu web <file.kp> [-o page.html]",
        ),
        ("install", "colors", "usage: khipu install"),
        (
            "fmt",
            "--chekc a.kp",
            "khipu fmt has no option '--chekc'; did you mean '--check'?",
        ),
        (
            "explain",
            "--all",
            "khipu explain has no option '--all'; usage: khipu explain [code]",
        ),
    ] {
        assert_eq!(check(name, text), Err(message.to_string()));
    }
}

#[test]
fn help_names_every_command_option_and_exit_status() {
    let text = overview();
    for command in COMMANDS {
        assert!(text.contains(&format!("\n  {} ", command.name)));
        assert!(command.help().starts_with(&command.usage()));
    }
    assert!(text.contains("  --allow <list>  "), "{text}");
    assert!(text.lines().all(|line| line.len() <= 90), "{text}");
    assert_eq!(
        find("fmt").unwrap().help(),
        "usage: khipu fmt [--check] <file.kp>...

Give files the one standard layout.

  --check  change nothing, only say which files are not formatted
"
    );
}
