crate::value::natives! {
    "files are not available here",
    "make_folder#" => make_folder,
    "delete_folder#" => delete_folder,
    "copy_file#" => copy_file,
    "copy_folder#" => copy_folder,
    "move_file#" => move_file,
    "file_info#" => info,
    "file_permissions#" => set_permissions,
    "walk_folder#" => walk,
    "find_files#" => find,
    "temporary#" => temporary,
    "replace_file#" => replace,
    "read_piece#" => read_piece,
    "follow_file#" => follow,
    "watch_files#" => watch,
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::collections::HashSet;
    use std::fs::{self, File, Metadata, Permissions};
    use std::hash::{BuildHasher, RandomState};
    use std::io::{Error, ErrorKind, Read, Seek, SeekFrom, Write};
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::time::Duration;

    use crate::allow;
    use crate::changes::Watcher;
    use crate::feed::{Lines, Room};
    use crate::stdlib::{failed, whole};
    use crate::task::{self, Slot};
    use crate::value::{Value, expect_text as text};

    const PIECE: usize = 64 * 1024;
    const PAUSE: Duration = Duration::from_millis(100);
    const MOST_CHANGES: usize = 4096;

    fn place(path: &str) -> PathBuf {
        Path::new(path).components().collect()
    }

    fn shown(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    fn is_folder(path: &Path) -> bool {
        path.symlink_metadata().is_ok_and(|found| found.is_dir())
    }

    pub fn make_folder(args: &[Value]) -> Result<Value, String> {
        let path = text(&args[0], "File.make_folder")?;
        allow::file(path)?;
        fs::create_dir_all(path)
            .map(|()| Value::None)
            .map_err(|error| match error.kind() {
                ErrorKind::AlreadyExists => {
                    format!("cannot make the folder {path}: there is a file of that name")
                }
                _ => failed("make the folder", path, error),
            })
    }

    pub fn delete_folder(args: &[Value]) -> Result<Value, String> {
        let path = text(&args[0], "File.delete_folder")?;
        allow::entry(path)?;
        let at = place(path);
        let refused = |error| failed("delete the folder", path, error);
        let found = at.symlink_metadata().map_err(refused)?;
        if !found.is_dir() {
            return Err(format!(
                "cannot delete the folder {path}: it is not a folder, use File.delete"
            ));
        }
        if matches!(args[1], Value::Bool(true)) {
            fs::remove_dir_all(&at)
        } else {
            fs::remove_dir(&at)
        }
        .map(|()| Value::None)
        .map_err(|error| match error.kind() {
            ErrorKind::DirectoryNotEmpty => format!(
                "cannot delete the folder {path}: it is not empty, File.delete_folder_and_contents deletes what is in it too"
            ),
            _ => refused(error),
        })
    }

    fn same(from: &Path, to: &Path) -> bool {
        match (from.metadata(), to.metadata()) {
            (Ok(from), Ok(to)) => (from.dev(), from.ino()) == (to.dev(), to.ino()),
            _ => false,
        }
    }

    fn copy_one(from: &Path, to: &Path) -> Result<(), String> {
        let refused = |reason: &str| {
            Err(format!(
                "cannot copy {} to {}: {reason}",
                from.display(),
                to.display()
            ))
        };
        let source = from
            .metadata()
            .map_err(|error| failed("copy", &shown(from), error))?;
        if source.is_dir() {
            return refused("it is a folder, use File.copy_folder");
        }
        if !source.is_file() {
            return refused("it is not a file");
        }
        if same(from, to) {
            return refused("they are the same file");
        }
        match fs::copy(from, to) {
            Ok(_) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                refused("the folder to copy to does not exist")
            }
            Err(error) => Err(failed(
                "copy",
                &format!("{} to {}", from.display(), to.display()),
                error,
            )),
        }
    }

    pub fn copy_file(args: &[Value]) -> Result<Value, String> {
        let from = text(&args[0], "File.copy")?;
        let to = text(&args[1], "File.copy")?;
        allow::file(from)?;
        allow::file(to)?;
        copy_one(Path::new(from), Path::new(to)).map(|()| Value::None)
    }

    fn sorted_entries(folder: &Path) -> Result<Vec<fs::DirEntry>, Error> {
        let mut entries = fs::read_dir(folder)?.collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(fs::DirEntry::file_name);
        Ok(entries)
    }

    fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
        let real = |path: &Path| allow::real(path).unwrap_or_else(|| path.to_path_buf());
        if real(to).starts_with(real(from)) {
            return Err(format!(
                "cannot copy {} to {}: that is inside it",
                from.display(),
                to.display()
            ));
        }
        let mut made: Vec<(PathBuf, Permissions)> = Vec::new();
        let mut left = vec![(from.to_path_buf(), to.to_path_buf())];
        while let Some((from, to)) = left.pop() {
            let read = |error| failed("copy", &shown(&from), error);
            let permissions = from.metadata().map_err(read)?.permissions();
            allow::file(&shown(&to))?;
            fs::create_dir_all(&to)
                .map_err(|error| failed("make the folder", &shown(&to), error))?;
            for entry in sorted_entries(&from).map_err(read)? {
                let (from, to) = (entry.path(), to.join(entry.file_name()));
                let found = entry
                    .file_type()
                    .map_err(|error| failed("copy", &shown(&from), error))?;
                if found.is_dir() {
                    left.push((from, to));
                    continue;
                }
                if to.is_symlink() {
                    fs::remove_file(&to).map_err(|error| failed("replace", &shown(&to), error))?;
                }
                if found.is_symlink() {
                    fs::read_link(&from)
                        .and_then(|target| std::os::unix::fs::symlink(target, &to))
                        .map_err(|error| {
                            let both = format!("{} to {}", from.display(), to.display());
                            failed("copy", &both, error)
                        })?;
                } else {
                    copy_one(&from, &to)?;
                }
            }
            made.push((to, permissions));
        }
        for (folder, permissions) in made.into_iter().rev() {
            fs::set_permissions(&folder, permissions)
                .map_err(|error| failed("copy the permissions to", &shown(&folder), error))?;
        }
        Ok(())
    }

    pub fn copy_folder(args: &[Value]) -> Result<Value, String> {
        let from = text(&args[0], "File.copy_folder")?;
        let to = text(&args[1], "File.copy_folder")?;
        allow::file(from)?;
        allow::file(to)?;
        if Path::new(from).is_file() {
            return Err(format!(
                "cannot copy {from} to {to}: it is a file, use File.copy"
            ));
        }
        copy_tree(Path::new(from), Path::new(to)).map(|()| Value::None)
    }

    pub fn move_file(args: &[Value]) -> Result<Value, String> {
        let from = text(&args[0], "File.move")?;
        let to = text(&args[1], "File.move")?;
        allow::entry(from)?;
        allow::entry(to)?;
        let (source, target) = (place(from), place(to));
        let refused = |error: Error| {
            if source.symlink_metadata().is_err() {
                return failed("move", from, error);
            }
            if error.kind() == ErrorKind::NotFound {
                return format!(
                    "cannot move {from} to {to}: the folder to move it to does not exist"
                );
            }
            failed("move", &format!("{from} to {to}"), error)
        };
        match fs::rename(&source, &target) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::CrossesDevices => {
                carry(&source, &target, refused)?;
            }
            Err(error) => return Err(refused(error)),
        }
        Ok(Value::None)
    }

    fn carry(
        source: &Path,
        target: &Path,
        refused: impl Fn(Error) -> String,
    ) -> Result<(), String> {
        let beside = beside(target);
        let done = if is_folder(source) {
            copy_tree(source, &beside)
        } else if source.is_symlink() {
            fs::read_link(source)
                .and_then(|to| std::os::unix::fs::symlink(to, &beside))
                .map_err(&refused)
        } else {
            copy_one(source, &beside)
        };
        let done = done.and_then(|()| fs::rename(&beside, target).map_err(&refused));
        let left = if done.is_ok() {
            source
        } else {
            beside.as_path()
        };
        let removed = if is_folder(left) {
            fs::remove_dir_all(left)
        } else {
            fs::remove_file(left)
        };
        done.and_then(|()| removed.map_err(refused))
    }

    fn random_name() -> String {
        format!("khipu-{:016x}", RandomState::new().hash_one(0))
    }

    fn beside(path: &Path) -> PathBuf {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let kept: String = name.chars().take(50).collect();
        path.with_file_name(format!(".{kept}.{}", random_name()))
    }

    fn kind(found: &Metadata) -> &'static str {
        if found.is_dir() {
            "folder"
        } else if found.is_file() {
            "file"
        } else if found.is_symlink() {
            "link"
        } else {
            "other"
        }
    }

    pub fn info(args: &[Value]) -> Result<Value, String> {
        let path = text(&args[0], "File.info")?;
        allow::file(path)?;
        let at = Path::new(path);
        let own = at
            .symlink_metadata()
            .map_err(|error| failed("look at", path, error))?;
        let link = own
            .is_symlink()
            .then(|| fs::read_link(at))
            .transpose()
            .map_err(|error| failed("look at", path, error))?;
        let found = at.metadata().unwrap_or(own);
        let changed = found.mtime() as f64 + found.mtime_nsec() as f64 / 1e9;
        Ok(Value::list(vec![
            Value::Number(found.len() as f64),
            Value::str(kind(&found)),
            Value::Number(changed),
            Value::text(format!("{:03o}", found.mode() & 0o7777)),
            link.map_or(Value::None, |to| Value::text(shown(&to))),
        ]))
    }

    pub fn set_permissions(args: &[Value]) -> Result<Value, String> {
        let path = text(&args[0], "File.set_permissions")?;
        let wanted = text(&args[1], "File.set_permissions")?;
        allow::file(path)?;
        let mode = Some(wanted)
            .filter(|wanted| (3..=4).contains(&wanted.len()))
            .filter(|wanted| wanted.bytes().all(|digit| (b'0'..=b'7').contains(&digit)))
            .and_then(|wanted| u32::from_str_radix(wanted, 8).ok())
            .ok_or_else(|| {
                format!(
                    "'permissions' should be three or four digits from 0 to 7, such as \"644\", got \"{wanted}\""
                )
            })?;
        fs::set_permissions(path, Permissions::from_mode(mode))
            .map(|()| Value::None)
            .map_err(|error| failed("set the permissions of", path, error))
    }

    fn paths(found: impl IntoIterator<Item = PathBuf>) -> Value {
        Value::list(
            found
                .into_iter()
                .map(|path| Value::text(shown(&path)))
                .collect(),
        )
    }

    fn gone(error: &Error) -> bool {
        matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
    }

    pub fn walk(args: &[Value]) -> Result<Value, String> {
        let root = text(&args[0], "File.walk")?;
        allow::file(root)?;
        let mut found = Vec::new();
        let mut left = Vec::new();
        let look = |folder: &Path, left: &mut Vec<(PathBuf, bool)>| {
            let entries = sorted_entries(folder)?;
            left.extend(entries.iter().rev().map(|entry| {
                let folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
                (entry.path(), folder)
            }));
            Ok::<(), Error>(())
        };
        look(Path::new(root), &mut left).map_err(|error| failed("list", root, error))?;
        while let Some((path, folder)) = left.pop() {
            if folder {
                match look(&path, &mut left) {
                    Err(error) if !gone(&error) => {
                        return Err(failed("list", &shown(&path), error));
                    }
                    _ => {}
                }
            }
            found.push(path);
        }
        Ok(paths(found))
    }

    pub(super) fn fits(pattern: &str, name: &str) -> bool {
        let (pattern, name): (Vec<char>, Vec<char>) =
            (pattern.chars().collect(), name.chars().collect());
        let (mut p, mut n) = (0, 0);
        let mut star = None;
        while n < name.len() {
            match pattern.get(p) {
                Some('*') => {
                    star = Some((p, n));
                    p += 1;
                }
                Some(wanted) if *wanted == '?' || *wanted == name[n] => {
                    p += 1;
                    n += 1;
                }
                _ => {
                    let Some((at, taken)) = star else {
                        return false;
                    };
                    star = Some((at, taken + 1));
                    p = at + 1;
                    n = taken + 1;
                }
            }
        }
        pattern[p..].iter().all(|left| *left == '*')
    }

    pub fn find(args: &[Value]) -> Result<Value, String> {
        let pattern = text(&args[0], "File.find")?;
        let mut parts: Vec<&str> = pattern.split('/').filter(|part| !part.is_empty()).collect();
        parts.dedup_by(|a, b| *a == "**" && *b == "**");
        if parts.last() == Some(&"**") {
            parts.push("*");
        }
        let wild = |part: &str| part.contains(['*', '?']);
        let start = PathBuf::from(if pattern.starts_with('/') { "/" } else { "" });
        let mut found = Vec::new();
        let mut seen = HashSet::new();
        let mut left = vec![(start, 0)];
        while let Some((path, at)) = left.pop() {
            let Some(part) = parts.get(at) else {
                if !path.as_os_str().is_empty() {
                    found.push(path);
                }
                continue;
            };
            if !seen.insert((path.clone(), at)) {
                continue;
            }
            if !wild(part) {
                let next = path.join(part);
                allow::file(&shown(&next))?;
                if next.symlink_metadata().is_ok() {
                    left.push((next, at + 1));
                }
                continue;
            }
            if *part == "**" {
                left.push((path.clone(), at + 1));
            }
            let folder = if path.as_os_str().is_empty() {
                Path::new(".")
            } else {
                &path
            };
            allow::file(&shown(folder))?;
            let entries =
                match fs::read_dir(folder).and_then(Iterator::collect::<Result<Vec<_>, _>>) {
                    Ok(entries) => entries,
                    Err(error) if gone(&error) => continue,
                    Err(error) => return Err(failed("list", &shown(folder), error)),
                };
            for entry in entries {
                let name = entry.file_name();
                if *part == "**" {
                    if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                        left.push((path.join(name), at));
                    }
                } else if fits(part, &name.to_string_lossy()) {
                    left.push((path.join(name), at + 1));
                }
            }
        }
        found.sort();
        found.dedup();
        Ok(paths(found))
    }

    pub fn temporary(args: &[Value]) -> Result<Value, String> {
        let folder = std::env::temp_dir();
        let within = shown(&folder);
        allow::file(&within)?;
        let path = folder.join(random_name());
        if matches!(args[0], Value::Bool(true)) {
            fs::create_dir(&path)
                .and_then(|()| fs::set_permissions(&path, Permissions::from_mode(0o700)))
        } else {
            File::options()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
                .map(drop)
        }
        .map_err(|error| failed("make a temporary file in", &within, error))?;
        crate::ending::temporary(path.clone());
        Ok(Value::text(shown(&path)))
    }

    pub fn replace(args: &[Value]) -> Result<Value, String> {
        let path = text(&args[0], "File.replace")?;
        allow::file(path)?;
        let contents: &[u8] = match &args[1] {
            Value::Str(text) => text.as_bytes(),
            Value::Bytes(bytes) => bytes,
            other => {
                return Err(format!(
                    "File.replace needs a string or bytes, got {}",
                    other.type_name()
                ));
            }
        };
        let target = fs::canonicalize(path).unwrap_or_else(|_| place(path));
        if target.is_dir() {
            return Err(format!("cannot write {path}: it is a folder"));
        }
        let beside = beside(&target);
        let write = || {
            let mut file = File::options().write(true).create_new(true).open(&beside)?;
            if let Ok(old) = target.metadata() {
                file.set_permissions(old.permissions())?;
            }
            file.write_all(contents)?;
            file.sync_all()?;
            fs::rename(&beside, &target)?;
            let folder = target
                .parent()
                .filter(|folder| !folder.as_os_str().is_empty());
            let _ =
                File::open(folder.unwrap_or(Path::new("."))).and_then(|folder| folder.sync_all());
            Ok(())
        };
        write().map(|()| Value::None).map_err(|error| {
            let _ = fs::remove_file(&beside);
            failed("write", path, error)
        })
    }

    fn at_least_0(value: &Value, what: &str, name: &str) -> Result<u64, String> {
        let number = whole(value, what)?;
        u64::try_from(number).map_err(|_| format!("'{name}' should be 0 or more, got {number}"))
    }

    pub fn read_piece(args: &[Value]) -> Result<Value, String> {
        let path = text(&args[0], "File.read_piece")?;
        allow::file(path)?;
        let start = at_least_0(&args[1], "File.read_piece", "start")?;
        let length = at_least_0(&args[2], "File.read_piece", "length")?;
        let read = || {
            let mut file = File::open(path)?;
            file.seek(SeekFrom::Start(start))?;
            let mut piece = Vec::new();
            file.take(length).read_to_end(&mut piece)?;
            Ok(piece)
        };
        read()
            .map(|piece| Value::Bytes(Rc::new(piece)))
            .map_err(|error| failed("read", path, error))
    }

    fn open_file(path: &str) -> Result<File, String> {
        allow::file(path)?;
        let refused = |error| failed("follow", path, error);
        if !Path::new(path).metadata().map_err(refused)?.is_file() {
            return Err(format!("cannot follow {path}: it is not a file"));
        }
        File::open(path).map_err(refused)
    }

    pub fn follow(args: &[Value]) -> Result<Value, String> {
        let path = text(&args[0], "File.follow")?.to_string();
        let start = at_least_0(&args[1], "File.follow", "start")?;
        let file = open_file(&path)?;
        let channel = crate::feed::channel("a file that is followed");
        let lines = Lines::new(&channel);
        std::thread::Builder::new()
            .name("khipu-follow".to_string())
            .spawn(move || {
                let mut lines = lines;
                if let Err(error) = go_on_reading(&path, file, start, &mut lines) {
                    lines.fail(error);
                }
            })
            .map_err(|error| failed("follow", "the file", error))?;
        Ok(Value::Channel(channel))
    }

    fn go_on_reading(
        path: &str,
        mut file: File,
        mut at: u64,
        lines: &mut Lines,
    ) -> Result<(), String> {
        let refused = |error| failed("read", path, error);
        let mut piece = vec![0; PIECE];
        file.seek(SeekFrom::Start(at)).map_err(refused)?;
        loop {
            match lines.room() {
                Room::Gone => return Ok(()),
                Room::Full => {
                    std::thread::sleep(PAUSE / 10);
                    continue;
                }
                Room::Free => {}
            }
            let read = file.read(&mut piece).map_err(refused)?;
            if read > 0 {
                at += read as u64;
                lines.add(&piece[..read]);
                continue;
            }
            let own = file.metadata().map_err(refused)?;
            if own.len() < at {
                at = 0;
                lines.break_off();
                file.rewind().map_err(refused)?;
                continue;
            }
            if let Ok(now) = Path::new(path).metadata()
                && (now.dev(), now.ino()) != (own.dev(), own.ino())
                && now.is_file()
            {
                at = 0;
                lines.break_off();
                file = open_file(path)?;
                continue;
            }
            std::thread::sleep(PAUSE);
        }
    }

    pub fn watch(args: &[Value]) -> Result<Value, String> {
        let path = text(&args[0], "File.watch")?;
        allow::file(path)?;
        let refused = |error| failed("watch", path, error);
        Path::new(path).metadata().map_err(refused)?;
        let mut watcher = Watcher::new(vec![PathBuf::from(path)]);
        let channel = crate::feed::channel("a folder that is watched");
        let heard = std::sync::Arc::downgrade(&channel);
        std::thread::Builder::new()
            .name("khipu-watch".to_string())
            .spawn(move || {
                loop {
                    let changes = watcher.next(Duration::from_secs(1));
                    let Some(channel) = heard.upgrade().filter(|channel| task::open(channel))
                    else {
                        return;
                    };
                    for change in changes {
                        task::deliver_record(
                            &channel,
                            vec![
                                ("path".to_string(), Slot::Str(shown(&change.path))),
                                ("kind".to_string(), Slot::Str(change.kind.to_string())),
                            ],
                        );
                    }
                    drop(channel);
                    while heard
                        .upgrade()
                        .is_some_and(|channel| task::pending(&channel) >= MOST_CHANGES)
                    {
                        std::thread::sleep(PAUSE);
                    }
                }
            })
            .map_err(refused)?;
        Ok(Value::Channel(channel))
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
