crate::value::natives! {
    "facts about the process are not available in the playground",
    "cwd#" => cwd,
    "pid#" => pid,
    "hostname#" => hostname,
    "platform#" => platform,
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use crate::value::Value;

    pub fn cwd(_: &[Value]) -> Result<Value, String> {
        let folder = std::env::current_dir()
            .map_err(|error| format!("cannot read the folder the program runs in: {error}"))?;
        match folder.to_str() {
            Some(folder) => Ok(Value::str(folder)),
            None => Err(format!(
                "cannot use the folder the program runs in: {} is not valid text",
                folder.display()
            )),
        }
    }

    pub fn pid(_: &[Value]) -> Result<Value, String> {
        Ok(Value::Number(f64::from(std::process::id())))
    }

    pub fn hostname(_: &[Value]) -> Result<Value, String> {
        let mut name = [0u8; 256];
        // SAFETY: the kernel writes at most the given length into the live array, whose last byte stays 0.
        let failed = unsafe { libc::gethostname(name.as_mut_ptr().cast(), name.len() - 1) } != 0;
        if failed {
            return Err(format!(
                "cannot read the name of this computer: {}",
                std::io::Error::last_os_error()
            ));
        }
        let end = name.iter().position(|byte| *byte == 0).unwrap_or(0);
        Ok(Value::text(
            String::from_utf8_lossy(&name[..end]).into_owned(),
        ))
    }

    pub fn platform(_: &[Value]) -> Result<Value, String> {
        Ok(Value::str(std::env::consts::OS))
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
