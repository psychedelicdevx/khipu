"""Changes src/http/server.rs so that KHIPU_WORKERS sets the number of workers and the
times of packing and unpacking go to standard error. For measuring only."""

import pathlib

path = pathlib.Path(__file__).resolve().parents[2] / "src/http/server.rs"
text = path.read_text()


def change(old, new, times=1):
    global text
    assert text.count(old) >= times, old
    text = text.replace(old, new, times)


change(
    "        .clamp(MIN_WORKERS, MAX_WORKERS);",
    """        .clamp(MIN_WORKERS, MAX_WORKERS);
    let workers = std::env::var("KHIPU_WORKERS")
        .ok()
        .and_then(|count| count.parse().ok())
        .unwrap_or(workers);""",
)
change(
    "    for task in tasks {\n        let packed = Ready::pack(&handler);",
    """    for task in tasks {
        let start = Instant::now();
        let packed = Ready::pack(&handler);
        eprintln!("pack {}", start.elapsed().as_micros());""",
)
change(
    "    let mut ready = Ready::new(packed);",
    """    let start = Instant::now();
    let mut ready = Ready::new(packed);
    eprintln!("unpack {}", start.elapsed().as_micros());""",
)
path.write_text(text)
