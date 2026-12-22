#[path = "../../tests/common/port.rs"]
mod port;

use std::net::{TcpListener, TcpStream};

pub(super) use port::free_port;

pub(super) fn pair() -> (TcpStream, TcpStream) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let client = TcpStream::connect(address).unwrap();
    let (server, _) = listener.accept().unwrap();
    (client, server)
}
