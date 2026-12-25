use std::io::{BufRead, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

use super::server::{MAX_BODY, SharedStream, Ticket, lock, send_all};
use crate::task::{Channel, Endpoint, Slot};
use crate::value::Value;

pub(super) const HEARTBEAT: Duration = Duration::from_secs(15);
const BUSY: Duration = Duration::from_millis(1);
const PAUSE: Duration = Duration::from_millis(5);
const AHEAD: usize = 64;

pub(super) struct Listener {
    open: Mutex<Option<(SharedStream, Ticket)>>,
    timeout: Duration,
    writing: Mutex<()>,
    ended: AtomicBool,
    channel: Weak<Channel>,
}

impl Listener {
    fn new(
        ticket: Ticket,
        stream: SharedStream,
        timeout: Duration,
        channel: &Arc<Channel>,
    ) -> Listener {
        Listener {
            open: Mutex::new(Some((stream, ticket))),
            timeout,
            writing: Mutex::new(()),
            ended: AtomicBool::new(false),
            channel: Arc::downgrade(channel),
        }
    }

    fn turn(&self) -> MutexGuard<'_, ()> {
        lock(&self.writing)
    }

    pub(super) fn stream(&self) -> Option<SharedStream> {
        let open = lock(&self.open);
        open.as_ref().map(|(stream, _)| Arc::clone(stream))
    }

    pub(super) fn gone(&self) -> bool {
        lock(&self.open).is_none()
    }

    pub(super) fn leave(&self) {
        let open = lock(&self.open).take();
        if let Some((stream, _)) = open {
            lock(&stream).close();
        }
        if let Some(channel) = self.channel.upgrade() {
            crate::task::seal(&channel);
        }
    }

    pub(super) fn heard(&self) -> Option<SharedStream> {
        let stream = self.stream()?;
        let mut scratch = [0; 1024];
        let read = lock(&stream).read(&mut scratch);
        let open = match read {
            Ok(read) => read > 0,
            Err(error) => matches!(
                error.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
            ),
        };
        open.then_some(stream)
    }

    pub(super) fn beat(&self) {
        let Ok(_turn) = self.writing.try_lock() else {
            return;
        };
        let stream = self.stream();
        if stream.is_some_and(|stream| send_all(&stream, b":\n\n", BUSY).is_err()) {
            self.leave();
        }
    }

    fn write(&self, bytes: &[u8]) -> bool {
        let sent = self
            .stream()
            .is_some_and(|stream| send_all(&stream, bytes, self.timeout).is_ok());
        if !sent {
            self.leave();
        }
        sent
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.leave();
    }
}

impl Endpoint for Listener {
    fn send(&self, value: &Value) -> Result<bool, String> {
        let event = written(value)?;
        let _turn = self.turn();
        if self.ended.load(Ordering::SeqCst) {
            return Err("cannot send on a closed channel".to_string());
        }
        Ok(self.write(event.as_bytes()))
    }

    fn close(&self, _: u16, _: &str) {
        let _turn = self.turn();
        if !self.gone() {
            self.ended.store(true, Ordering::SeqCst);
        }
        self.leave();
    }

    fn protocol(&self) -> Option<String> {
        None
    }
}

pub(super) fn begin(
    stream: &SharedStream,
    ticket: Ticket,
    timeout: Duration,
    head: &[u8],
    channel: &Arc<Channel>,
) -> Result<Arc<Listener>, String> {
    let listener = Arc::new(Listener::new(ticket, Arc::clone(stream), timeout, channel));
    let port: Arc<dyn Endpoint> = Arc::clone(&listener) as _;
    let turn = listener.turn();
    let (sent, closed) = crate::task::attach(channel, port)?;
    let mut bytes = head.to_vec();
    for event in &sent {
        match written(event) {
            Ok(event) => bytes.extend_from_slice(event.as_bytes()),
            Err(wrong) => {
                lock(&listener.open).take();
                return Err(wrong);
            }
        }
    }
    lock(stream).wait(None);
    listener.write(&bytes);
    if closed {
        listener.leave();
    }
    drop(turn);
    Ok(listener)
}

fn written(value: &Value) -> Result<String, String> {
    let mut event = String::new();
    match value {
        Value::Str(text) => put_data(&mut event, text),
        Value::Record(record) => {
            for (name, value) in record.borrow().iter() {
                match (&**name, value) {
                    (_, Value::None) => {}
                    ("data", Value::Str(text)) => put_data(&mut event, text),
                    ("data", value) => {
                        put_data(&mut event, &super::to_json(value)?.to_string());
                    }
                    ("event" | "id", Value::Str(text)) if !text.contains(['\n', '\r', '\0']) => {
                        event += &format!("{name}: {}\n", text.as_str());
                    }
                    ("event" | "id", value) => {
                        return Err(format!(
                            "'{name}' of an event should be a string on one line, got {value:?}"
                        ));
                    }
                    ("retry", Value::Number(seconds)) if *seconds >= 0.0 && seconds.is_finite() => {
                        event += &format!("retry: {}\n", (seconds * 1000.0).round());
                    }
                    ("retry", value) => {
                        return Err(format!(
                            "'retry' of an event should be a number of seconds from 0 up, got {value:?}"
                        ));
                    }
                    (other, _) => {
                        return Err(format!(
                            "an event has no field '{other}', the fields are data, event, id and retry"
                        ));
                    }
                }
            }
        }
        other => {
            return Err(format!(
                "an event should be a string or a record, got {}",
                other.type_name()
            ));
        }
    }
    event.push('\n');
    Ok(event)
}

fn put_data(event: &mut String, text: &str) {
    let text = text.replace("\r\n", "\n");
    for line in text.split(['\n', '\r']) {
        event.push_str("data: ");
        event.push_str(line);
        event.push('\n');
    }
}

struct Stream {
    hang_up: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    channel: Weak<Channel>,
}

impl Stream {
    fn closed(&self) -> bool {
        lock(&self.hang_up).is_none()
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.close(1000, "");
    }
}

impl Endpoint for Stream {
    fn send(&self, _: &Value) -> Result<bool, String> {
        Err("the events of a server can only be received".to_string())
    }

    fn close(&self, _: u16, _: &str) {
        if let Some(channel) = self.channel.upgrade() {
            crate::task::seal(&channel);
        }
        let hang_up = lock(&self.hang_up).take();
        if let Some(hang_up) = hang_up {
            hang_up();
        }
    }

    fn protocol(&self) -> Option<String> {
        None
    }
}

pub(super) fn read(
    url: String,
    body: impl Read + Send + 'static,
    hang_up: impl FnOnce() + Send + 'static,
) -> Result<Value, String> {
    let mut made = None;
    let channel = crate::task::endpoint(|channel| {
        let stream = Arc::new(Stream {
            hang_up: Mutex::new(Some(Box::new(hang_up))),
            channel,
        });
        made = Some(Arc::downgrade(&stream));
        stream
    });
    let stream = made.unwrap_or_default();
    let sink = Arc::downgrade(&channel);
    let failed = |error| format!("cannot start the reader of {url}: {error}");
    let from = url.clone();
    std::thread::Builder::new()
        .name("khipu-events".to_string())
        .spawn(move || {
            let ended = each(std::io::BufReader::new(body), |event| {
                loop {
                    let Some(channel) = sink.upgrade() else {
                        return false;
                    };
                    if stream.upgrade().is_none_or(|stream| stream.closed()) {
                        return false;
                    }
                    if crate::task::pending(&channel) < AHEAD {
                        crate::task::deliver_record(&channel, event.fields());
                        return true;
                    }
                    drop(channel);
                    std::thread::sleep(PAUSE);
                }
            });
            match (sink.upgrade(), ended) {
                (Some(channel), Err(reason))
                    if stream.upgrade().is_some_and(|stream| !stream.closed()) =>
                {
                    let message = format!("lost the connection to {from}: {reason}");
                    crate::task::fail(&channel, message);
                }
                (Some(channel), _) => crate::task::seal(&channel),
                (None, _) => {}
            }
        })
        .map_err(failed)?;
    Ok(Value::Channel(channel))
}

#[derive(Debug, Default, PartialEq)]
struct Event {
    data: Option<String>,
    event: Option<String>,
    id: Option<String>,
    retry: Option<f64>,
}

impl Event {
    fn fields(&self) -> Vec<(String, Slot)> {
        let text = |text: &Option<String>| text.clone().map_or(Slot::None, Slot::Str);
        vec![
            ("data".to_string(), text(&self.data)),
            (
                "event".to_string(),
                Slot::Str(self.event.clone().unwrap_or_else(|| "message".into())),
            ),
            ("id".to_string(), text(&self.id)),
            (
                "retry".to_string(),
                self.retry.map_or(Slot::None, Slot::Number),
            ),
        ]
    }

    fn size(&self) -> usize {
        self.data.as_ref().map_or(0, String::len)
    }

    fn line(&mut self, line: &str) {
        let (name, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        match name {
            "data" => match &mut self.data {
                Some(data) => {
                    data.push('\n');
                    data.push_str(value);
                }
                None => self.data = Some(value.to_string()),
            },
            "event" if !value.is_empty() => self.event = Some(value.to_string()),
            "id" if !value.contains('\0') => self.id = Some(value.to_string()),
            "retry" if value.bytes().all(|byte| byte.is_ascii_digit()) => {
                self.retry = value.parse().ok().map(|millis: f64| millis / 1000.0);
            }
            _ => {}
        }
    }
}

fn each(mut body: impl BufRead, mut deliver: impl FnMut(&Event) -> bool) -> Result<(), String> {
    let mut event = Event::default();
    let mut line = Vec::new();
    let mut first = true;
    let mut returned = false;
    loop {
        line.clear();
        let left = (MAX_BODY - event.size().min(MAX_BODY)) as u64 + 1;
        let read = next_line(&mut (&mut body).take(left), &mut line, &mut returned)
            .map_err(|error| error.to_string())?;
        if event.size() + line.len() > MAX_BODY {
            return Err(format!("an event is larger than {MAX_BODY} bytes"));
        }
        if !read {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&line);
        let text = if std::mem::take(&mut first) {
            text.strip_prefix('\u{feff}').unwrap_or(&text)
        } else {
            &text
        };
        if !text.is_empty() {
            event.line(text);
            continue;
        }
        let done = std::mem::take(&mut event);
        if (done.data.is_some() || done.retry.is_some()) && !deliver(&done) {
            return Ok(());
        }
    }
}

fn next_line(
    body: &mut impl BufRead,
    line: &mut Vec<u8>,
    returned: &mut bool,
) -> std::io::Result<bool> {
    loop {
        let ready = body.fill_buf()?;
        if ready.is_empty() {
            return Ok(false);
        }
        if std::mem::take(returned) && ready[0] == b'\n' {
            body.consume(1);
            continue;
        }
        let end = ready.iter().position(|byte| matches!(byte, b'\n' | b'\r'));
        let used = end.unwrap_or(ready.len());
        line.extend_from_slice(&ready[..used]);
        if end.is_some() {
            *returned = ready[used] == b'\r';
            body.consume(used + 1);
            return Ok(true);
        }
        body.consume(used);
    }
}

#[cfg(test)]
mod tests {
    use super::{Event, each, written};
    use crate::value::Value;

    fn events(text: &str) -> Vec<Event> {
        let mut found = Vec::new();
        each(text.as_bytes(), |event| {
            found.push(Event {
                data: event.data.clone(),
                event: event.event.clone(),
                id: event.id.clone(),
                retry: event.retry,
            });
            true
        })
        .unwrap();
        found
    }

    fn data(text: &str) -> Event {
        Event {
            data: Some(text.to_string()),
            ..Event::default()
        }
    }

    #[test]
    fn a_stream_is_read_event_by_event_with_every_kind_of_line_end() {
        let found = events(
            "\u{feff}: a comment\n\ndata: one\r\ndata:two\r\n\r\nevent: done\rid: 7\rretry: 1500\rdata\r\rdata: cut short",
        );
        assert_eq!(
            found,
            [
                data("one\ntwo"),
                Event {
                    data: Some(String::new()),
                    event: Some("done".to_string()),
                    id: Some("7".to_string()),
                    retry: Some(1.5),
                },
            ]
        );
    }

    #[test]
    fn an_event_is_written_so_that_it_reads_the_same() {
        let event = Value::record(vec![
            ("id".into(), Value::str("7")),
            ("event".into(), Value::str("note")),
            ("data".into(), Value::str("a\nb\r\n\rc")),
            ("retry".into(), Value::Number(2.0)),
        ]);
        let text = written(&event).unwrap();
        assert_eq!(
            text,
            "id: 7\nevent: note\ndata: a\ndata: b\ndata: \ndata: c\nretry: 2000\n\n"
        );
        assert_eq!(events(&text)[0].data.as_deref(), Some("a\nb\n\nc"));
        assert_eq!(written(&Value::str("")).unwrap(), "data: \n\n");
        let numbers = Value::list(vec![Value::Number(1.0)]);
        let event = Value::record(vec![("data".into(), numbers)]);
        assert_eq!(written(&event).unwrap(), "data: [1]\n\n");
    }

    #[test]
    fn something_that_is_not_an_event_is_named() {
        let field = |name: &str, value: Value| Value::record(vec![(name.into(), value)]);
        for (value, message) in [
            (
                Value::Number(1.0),
                "an event should be a string or a record, got number",
            ),
            (
                field("name", Value::str("x")),
                "an event has no field 'name', the fields are data, event, id and retry",
            ),
            (
                field("id", Value::str("a\nb")),
                "'id' of an event should be a string on one line, got \"a\\nb\"",
            ),
            (
                field("event", Value::Number(1.0)),
                "'event' of an event should be a string on one line, got 1",
            ),
            (
                field("retry", Value::Number(-1.0)),
                "'retry' of an event should be a number of seconds from 0 up, got -1",
            ),
        ] {
            assert_eq!(written(&value).unwrap_err(), message);
        }
    }
}
