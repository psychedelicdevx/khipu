use std::collections::BTreeMap;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime};

use signal_hook::consts::{SIGINT, SIGTERM};

const LOOK: Duration = Duration::from_millis(100);
const LEAVE: Duration = Duration::from_secs(11);

type Stamps = BTreeMap<PathBuf, Option<(SystemTime, u64)>>;

struct Watch {
    khipu: PathBuf,
    words: Vec<String>,
    programs: Vec<PathBuf>,
    checks: bool,
    stopped: Arc<AtomicBool>,
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let file = std::fs::metadata(path).ok()?;
    Some((file.modified().ok()?, file.len()))
}

fn again(stamps: &Stamps) -> Stamps {
    let look = |path: &PathBuf| (path.clone(), stamp(path));
    stamps.keys().map(look).collect()
}

fn time(took: Duration) -> String {
    if took < Duration::from_secs(1) {
        format!("{} ms", took.as_millis())
    } else {
        format!("{:.1} s", took.as_secs_f64())
    }
}

fn ending(status: ExitStatus) -> String {
    match status.code() {
        Some(0) => "ended".to_string(),
        Some(code) => format!("ended with status {code}"),
        None => "was stopped".to_string(),
    }
}

pub fn start(words: &[String]) -> Result<(), String> {
    let mut options = Vec::new();
    if crate::error::json() {
        options.push("--json".to_string());
    }
    if let Some(list) = crate::allow::given() {
        options.extend(["--allow".to_string(), list?]);
    }
    let cwd = std::env::current_dir().unwrap_or_default();
    let named: Vec<PathBuf> = words
        .iter()
        .filter(|word| word.ends_with(".kp"))
        .map(PathBuf::from)
        .collect();
    let (programs, checks) = match words[0].as_str() {
        "run" => (vec![crate::package::main_file(&cwd)?], true),
        "test" | "check" => (named, false),
        file if file.ends_with(".kp") => (vec![PathBuf::from(file)], true),
        other => {
            return Err(format!(
                "khipu watch takes a file, run, test or check, got '{other}'"
            ));
        }
    };
    let stopped = Arc::new(AtomicBool::new(false));
    for signal in [SIGINT, SIGTERM] {
        signal_hook::flag::register(signal, Arc::clone(&stopped))
            .map_err(|error| format!("cannot wait for signals: {error}"))?;
    }
    let khipu = std::env::current_exe().map_err(|error| format!("cannot find khipu: {error}"))?;
    let watch = Watch {
        khipu,
        words: [options, words.to_vec()].concat(),
        programs,
        checks,
        stopped,
    };
    watch.keep_running()
}

impl Watch {
    fn stamps(&self) -> Stamps {
        let mut paths = Vec::new();
        for program in &self.programs {
            let parts = crate::pack::parts(program);
            paths.extend(parts.files.into_iter().map(|(file, _)| file));
            paths.extend(parts.missing);
            let data = crate::build::data_of(program).unwrap_or_default();
            paths.extend(data.into_iter().map(|(_, file)| file));
            if let Ok(Some((root, _))) = crate::package::project(program) {
                paths.push(root.join(crate::package::MANIFEST));
            }
        }
        let look = |path: PathBuf| {
            let stamp = stamp(&path);
            (path, stamp)
        };
        paths.into_iter().map(look).collect()
    }

    fn keep_running(&self) -> Result<(), String> {
        loop {
            let mut seen = self.stamps();
            if std::io::stdout().is_terminal() {
                print!("\x1b[2J\x1b[3J\x1b[H");
                let _ = std::io::Write::flush(&mut std::io::stdout());
            }
            let started = Instant::now();
            let mut child = Command::new(&self.khipu)
                .args(&self.words)
                .spawn()
                .map_err(|error| format!("cannot start khipu: {error}"))?;
            let (mut running, mut looked) = (true, Instant::now());
            loop {
                sleep(LOOK / 20);
                if self.stopped.load(Ordering::Relaxed) {
                    stop(&mut child);
                    return Ok(());
                }
                if running && let Ok(Some(status)) = child.try_wait() {
                    running = false;
                    eprintln!(
                        "khipu watch: {} after {}; waiting for a change",
                        ending(status),
                        time(started.elapsed())
                    );
                }
                if looked.elapsed() < LOOK {
                    continue;
                }
                looked = Instant::now();
                let mut now = again(&seen);
                let Some(changed) = now.keys().find(|path| now[*path] != seen[*path]).cloned()
                else {
                    continue;
                };
                loop {
                    sleep(LOOK / 2);
                    let next = again(&now);
                    if next == now {
                        break;
                    }
                    now = next;
                }
                seen = self.stamps();
                let shown = crate::error::display(&changed);
                if running && self.checks && !self.passes() {
                    eprintln!(
                        "khipu watch: {shown} changed and has a mistake; what ran before goes on"
                    );
                    continue;
                }
                stop(&mut child);
                break;
            }
        }
    }

    fn passes(&self) -> bool {
        let files = self
            .programs
            .iter()
            .flat_map(|program| crate::pack::parts(program).files)
            .map(|(file, _)| file);
        Command::new(&self.khipu)
            .arg("check")
            .args(files)
            .status()
            .is_ok_and(|status| status.success())
    }
}

fn stop(child: &mut Child) {
    if !matches!(child.try_wait(), Ok(None)) {
        return;
    }
    let asked = Command::new("kill").arg(child.id().to_string()).status();
    let until = Instant::now() + LEAVE;
    while asked.as_ref().is_ok_and(ExitStatus::success) && Instant::now() < until {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        sleep(Duration::from_millis(5));
    }
    let _ = child.kill();
    let _ = child.wait();
}
