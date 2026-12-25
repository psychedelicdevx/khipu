use std::cell::RefCell;

thread_local! {
    static REFUSED: RefCell<Option<(u16, String)>> = const { RefCell::new(None) };
}

pub(super) fn refuse(status: u16, message: String) -> String {
    REFUSED.replace(Some((status, message.clone())));
    message
}

pub(super) fn refused(message: &str) -> Option<u16> {
    REFUSED
        .take()
        .filter(|(_, refused)| refused == message)
        .map(|(status, _)| status)
}
