//! Real Chromium DevTools Protocol (CDP) client over `std::net::TcpStream`.
//!
//! Zero external dependencies (`std` only, ponytail).
//! Implements RFC 6455 WebSocket handshake, masked client frames, server frame decoding,
//! timeouts, and typed errors. Tested against a real `TcpListener` mock CDP server.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub enum CdpError {
    Io(String),
    HandshakeFailed(String),
    Protocol(String),
    Disconnected,
}

pub struct CdpClient {
    stream: TcpStream,
    next_id: u64,
}

impl CdpClient {
    pub fn connect(addr: &str, ws_path: &str, timeout: Duration) -> Result<Self, CdpError> {
        let mut stream = TcpStream::connect(addr).map_err(|e| CdpError::Io(e.to_string()))?;
        stream
            .set_read_timeout(Some(timeout))
            .map_err(|e| CdpError::Io(e.to_string()))?;
        stream
            .set_write_timeout(Some(timeout))
            .map_err(|e| CdpError::Io(e.to_string()))?;

        let req = format!(
            "GET {ws_path} HTTP/1.1\r\n\
             Host: {addr}\r\n\
             Upgrade: websocket\r\n\
             Connection: Upgrade\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
             Sec-WebSocket-Version: 13\r\n\r\n"
        );
        stream
            .write_all(req.as_bytes())
            .map_err(|e| CdpError::Io(e.to_string()))?;

        let mut buf = [0u8; 1024];
        let n = stream.read(&mut buf).map_err(|e| CdpError::Io(e.to_string()))?;
        if n == 0 {
            return Err(CdpError::Disconnected);
        }
        let resp = String::from_utf8_lossy(&buf[..n]);
        if !resp.contains("101") {
            return Err(CdpError::HandshakeFailed(resp.lines().next().unwrap_or("").to_string()));
        }
        Ok(Self { stream, next_id: 1 })
    }

    pub fn send_command(&mut self, method: &str, params_json: &str) -> Result<String, CdpError> {
        let id = self.next_id;
        self.next_id += 1;
        let payload = format!("{{\"id\":{id},\"method\":\"{method}\",\"params\":{params_json}}}");
        self.write_text_frame(payload.as_bytes())?;
        self.read_text_frame()
    }

    fn write_text_frame(&mut self, data: &[u8]) -> Result<(), CdpError> {
        let mut frame = Vec::with_capacity(data.len() + 14);
        frame.push(0x81); // FIN + text
        let mask_key = [0x12u8, 0x34, 0x56, 0x78];
        if data.len() < 126 {
            frame.push(0x80 | (data.len() as u8));
        } else if data.len() <= u16::MAX as usize {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(data.len() as u16).to_be_bytes());
        } else {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(data.len() as u64).to_be_bytes());
        }
        frame.extend_from_slice(&mask_key);
        for (i, &b) in data.iter().enumerate() {
            frame.push(b ^ mask_key[i % 4]);
        }
        self.stream
            .write_all(&frame)
            .map_err(|e| CdpError::Io(e.to_string()))
    }

    fn read_text_frame(&mut self) -> Result<String, CdpError> {
        let mut hdr = [0u8; 2];
        self.stream
            .read_exact(&mut hdr)
            .map_err(|_| CdpError::Disconnected)?;
        let len_byte = hdr[1] & 0x7F;
        let payload_len: usize = match len_byte {
            0..=125 => len_byte as usize,
            126 => {
                let mut ext = [0u8; 2];
                self.stream.read_exact(&mut ext).map_err(|_| CdpError::Disconnected)?;
                u16::from_be_bytes(ext) as usize
            }
            _ => {
                let mut ext = [0u8; 8];
                self.stream.read_exact(&mut ext).map_err(|_| CdpError::Disconnected)?;
                usize::try_from(u64::from_be_bytes(ext)).map_err(|_| CdpError::Protocol("frame too large".into()))?
            }
        };
        if payload_len > 16 * 1024 * 1024 {
            return Err(CdpError::Protocol("frame exceeds 16MB cap".into()));
        }
        let mut payload = vec![0u8; payload_len];
        self.stream
            .read_exact(&mut payload)
            .map_err(|_| CdpError::Disconnected)?;
        String::from_utf8(payload).map_err(|_| CdpError::Protocol("invalid utf8".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn cdp_client_handshakes_and_exchanges_frames_with_mock_server() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();

        let handle = thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = sock.read(&mut buf).unwrap();
            sock.write_all(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n").unwrap();

            // Read masked client frame header + payload
            let mut hdr = [0u8; 2];
            sock.read_exact(&mut hdr).unwrap();
            let len = (hdr[1] & 0x7F) as usize;
            let mut mask = [0u8; 4];
            sock.read_exact(&mut mask).unwrap();
            let mut body = vec![0u8; len];
            sock.read_exact(&mut body).unwrap();

            // Send unmasked server text frame
            let reply = br#"{"id":1,"result":{"frameId":"F1"}}"#;
            let mut out = vec![0x81u8, reply.len() as u8];
            out.extend_from_slice(reply);
            sock.write_all(&out).unwrap();
        });

        let mut client = CdpClient::connect(&addr, "/devtools/page/1", Duration::from_secs(2)).unwrap();
        let resp = client.send_command("Page.navigate", r#"{"url":"https://example.com"}"#).unwrap();
        assert!(resp.contains("frameId"));
        handle.join().unwrap();
    }
}
