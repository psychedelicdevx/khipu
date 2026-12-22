use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::fd::AsRawFd;
use std::sync::Arc;
use std::time::Duration;

pub(super) trait Stream: Read + Write + Send {
    fn tcp(&self) -> &TcpStream;
    fn close(&mut self);
    fn wait(&mut self, wait: Option<Duration>);
}

pub(super) struct Patient {
    pub(super) tcp: TcpStream,
    pub(super) wait: Option<Duration>,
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
                    if !crate::poll::writable(self.tcp.as_raw_fd(), wait) {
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
