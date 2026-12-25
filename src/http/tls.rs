use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::fd::AsRawFd;
use std::sync::Arc;
use std::time::Duration;

pub(super) trait Stream: Read + Write + Send {
    fn tcp(&self) -> &TcpStream;
    fn close(&mut self);
    fn wait(&mut self, wait: Option<Duration>);
    fn linger(&mut self, _: Duration) -> bool {
        false
    }
}

pub(super) struct Patient {
    pub(super) tcp: TcpStream,
    pub(super) wait: Option<Duration>,
    pub(super) lingers: Option<bool>,
}

impl Read for Patient {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.tcp.read(buf)
    }
}

impl Write for Patient {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        loop {
            match (self.tcp.write(buf), self.wait) {
                (Err(error), Some(wait)) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    if self.lingers == Some(true)
                        || !crate::poll::writable(self.tcp.as_raw_fd(), wait)
                    {
                        return Err(std::io::ErrorKind::TimedOut.into());
                    }
                }
                (result, _) => return result,
            }
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Stream for Patient {
    fn tcp(&self) -> &TcpStream {
        &self.tcp
    }
    fn close(&mut self) {
        let _ = self.tcp.shutdown(std::net::Shutdown::Write);
    }
    fn wait(&mut self, wait: Option<Duration>) {
        self.wait = wait;
        if wait.is_none() && self.lingers == Some(true) {
            let _ = self.tcp.set_nonblocking(true);
            self.lingers = Some(false);
        }
    }
    fn linger(&mut self, next: Duration) -> bool {
        if self.lingers.is_none()
            && (self.tcp.set_read_timeout(Some(next)).is_err()
                || self.tcp.set_write_timeout(self.wait).is_err())
        {
            return false;
        }
        if self.lingers != Some(true) && self.tcp.set_nonblocking(false).is_err() {
            return false;
        }
        self.lingers = Some(true);
        true
    }
}

impl Stream for rustls::StreamOwned<rustls::ServerConnection, Patient> {
    fn tcp(&self) -> &TcpStream {
        &self.sock.tcp
    }
    fn close(&mut self) {
        self.conn.send_close_notify();
        let _ = self.conn.write_tls(&mut self.sock);
        self.sock.close();
    }
    fn wait(&mut self, wait: Option<Duration>) {
        self.sock.wait = wait;
    }
}
impl Stream for rustls::StreamOwned<rustls::ClientConnection, Patient> {
    fn tcp(&self) -> &TcpStream {
        &self.sock.tcp
    }
    fn close(&mut self) {
        self.conn.send_close_notify();
        let _ = self.conn.write_tls(&mut self.sock);
        self.sock.close();
    }
    fn wait(&mut self, wait: Option<Duration>) {
        self.sock.wait = wait;
    }
}
pub(super) fn crypto() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::aws_lc_rs::default_provider())
}

pub(crate) fn server_tls(
    cert_path: &str,
    key_path: &str,
) -> Result<Arc<rustls::ServerConfig>, String> {
    use rustls::pki_types::pem::PemObject;
    crate::allow::file(cert_path)?;
    crate::allow::file(key_path)?;
    let certs = rustls::pki_types::CertificateDer::pem_file_iter(cert_path)
        .map_err(|error| format!("cannot read certificate {cert_path}: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("cannot read certificate {cert_path}: {error}"))?;
    let key = rustls::pki_types::PrivateKeyDer::from_pem_file(key_path)
        .map_err(|error| format!("cannot read key {key_path}: {error}"))?;
    let config = rustls::ServerConfig::builder_with_provider(crypto())
        .with_safe_default_protocol_versions()
        .map_err(|error| format!("cannot build TLS config: {error}"))?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|error| format!("cannot build TLS config: {error}"))?;
    Ok(Arc::new(config))
}

pub(crate) fn client_tls(
    host: &str,
    certificate: Option<String>,
) -> Result<rustls::ClientConnection, String> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    if let Some(path) = certificate {
        use rustls::pki_types::pem::PemObject;
        crate::allow::file(&path)?;
        for cert in rustls::pki_types::CertificateDer::pem_file_iter(&path)
            .map_err(|error| format!("cannot read certificate {path}: {error}"))?
        {
            let cert = cert.map_err(|error| format!("cannot read certificate {path}: {error}"))?;
            roots
                .add(cert)
                .map_err(|error| format!("cannot use certificate {path}: {error}"))?;
        }
    }
    let config = rustls::ClientConfig::builder_with_provider(crypto())
        .with_safe_default_protocol_versions()
        .map_err(|error| format!("cannot start TLS with {host}: {error}"))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let name = rustls::pki_types::ServerName::try_from(host.to_string())
        .map_err(|_| format!("'{host}' is not a valid host name"))?;
    rustls::ClientConnection::new(Arc::new(config), name)
        .map_err(|error| format!("cannot start TLS with {host}: {error}"))
}

#[cfg(test)]
mod tests {
    use std::io::{ErrorKind, Read, Write};
    use std::time::{Duration, Instant};

    use super::{Patient, Stream};
    use crate::http::testing::pair;

    #[test]
    fn a_connection_waits_for_its_next_request_only_until_it_is_given_back() {
        let (mut client, server) = pair();
        server.set_nonblocking(true).unwrap();
        let mut stream = Patient {
            tcp: server,
            wait: Some(Duration::from_millis(50)),
            lingers: None,
        };
        let mut buf = [0u8; 8];
        assert_eq!(
            stream.read(&mut buf).unwrap_err().kind(),
            ErrorKind::WouldBlock
        );
        assert!(stream.linger(Duration::from_millis(50)));
        let asked = Instant::now();
        assert_eq!(
            stream.read(&mut buf).unwrap_err().kind(),
            ErrorKind::WouldBlock
        );
        assert!(asked.elapsed() >= Duration::from_millis(40));

        let writer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(5));
            client.write_all(b"next").unwrap();
            client
        });
        let read = (0..100).find_map(|_| stream.read(&mut buf).ok());
        assert_eq!(read, Some(4));
        let _client = writer.join().unwrap();

        let block = vec![0u8; 1 << 20];
        let refused = (0..64).find_map(|_| stream.write(&block).err()).unwrap();
        assert_eq!(refused.kind(), ErrorKind::TimedOut);

        stream.wait(None);
        let given_back = Instant::now();
        for _ in 0..20 {
            assert_eq!(
                stream.read(&mut buf).unwrap_err().kind(),
                ErrorKind::WouldBlock
            );
            let refused = (0..64).find_map(|_| stream.write(&block).err()).unwrap();
            assert_eq!(refused.kind(), ErrorKind::WouldBlock);
        }
        assert!(given_back.elapsed() < Duration::from_millis(40));
    }
}
