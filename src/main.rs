//! fastipp — CUPS backend for the Ricoh SP 220Nw: direct IPP Print-Job.
//!
//! Why this exists: the stock CUPS flow stalls ~130 s because the printer's
//! slow Get-Printer-Attributes round-trip blocks before any data is sent
//! (measured in captures/cups_trace.pcap). This backend skips ALL IPP
//! negotiation: it converts the job to PWG raster locally and sends a single
//! HTTP POST /ipp/print with a Print-Job (0x0002) — no Get-Printer-Attributes,
//! no Expect: 100-continue, Connection: close.
//!
//! Backend signature (CUPS):
//!   no args            -> print supported device URIs
//!   job-id user title copies options [file]  -> print the job

use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::unix::io::AsRawFd;
use std::process::ExitCode;
use std::time::{Duration, Instant};

extern "C" {
    fn raster_to_pwg(in_fd: i32, out_fd: i32) -> i32;
}

// No hardcoded addresses: the target comes exclusively from DEVICE_URI
// (fastipp://host:port/path), which CUPS passes when invoking the backend.

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();

    // Capability query: no arguments -> list supported device URIs.
    if args.len() < 2 {
        println!("network fastipp \"Unknown\" \"Fast Direct IPP\"");
        return ExitCode::SUCCESS;
    }

    // CUPS backend signature: job-id user title copies options [file]
    let user = args.get(2).cloned().unwrap_or_else(|| "user".to_string());
    let title = args.get(3).cloned().unwrap_or_else(|| "job".to_string());
    let in_path = args.get(6).cloned();

    let (host, port, path, printer_uri) = match target_from_device_uri() {
        Some(t) => t,
        None => {
            eprintln!(
                "fastipp: DEVICE_URI missing or invalid.\nUsage: create the queue with\n  \
                 lpadmin -p PRINTER -E -v 'fastipp://PRINTER_HOST:631/ipp/print' -P ricoh-sp220nw.ppd"
            );
            return ExitCode::from(1);
        }
    };

    // 1) Convert CUPS raster -> PWG raster into a temp file via libcupsimage.
    let tmp = std::env::temp_dir().join(format!("fastipp-{}.pwg", std::process::id()));
    let rc = {
        // CUPS either passes the job file as argv[6] or streams it on stdin (fd 0).
        let in_file = match &in_path {
            Some(p) => match std::fs::File::options().read(true).open(p) {
                Ok(f) => Some(f),
                Err(e) => {
                    eprintln!("fastipp: cannot open input raster {p}: {e}");
                    return ExitCode::from(1);
                }
            },
            None => None,
        };
        let in_fd = match &in_file {
            Some(f) => f.as_raw_fd(),
            None => 0, // job data arrives on stdin
        };
        let out_file = match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)
        {
            Ok(f) => f,
            Err(e) => {
                eprintln!("fastipp: cannot create temp {}: {e}", tmp.display());
                return ExitCode::from(1);
            }
        };
        let r = unsafe { raster_to_pwg(in_fd, out_file.as_raw_fd()) };
        drop(out_file);
        r
    };
    if rc != 0 {
        eprintln!("fastipp: raster_to_pwg failed with code {rc}");
        let _ = std::fs::remove_file(&tmp);
        return ExitCode::from(1);
    }
    let pwg = match std::fs::read(&tmp) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("fastipp: cannot read temp raster: {e}");
            let _ = std::fs::remove_file(&tmp);
            return ExitCode::from(1);
        }
    };
    let _ = std::fs::remove_file(&tmp);
    if pwg.len() < 68 {
        eprintln!("fastipp: PWG raster too small ({} bytes) — no pages?", pwg.len());
        return ExitCode::from(1);
    }

    // 2) Build the IPP Print-Job request (tags verified against
    //    /usr/include/cups/ipp.h and our capture of the printer's own
    //    dialog with CUPS).
    let mut req: Vec<u8> = Vec::with_capacity(pwg.len() + 256);
    req.extend_from_slice(&[0x02, 0x00]); // IPP version 2.0
    req.extend_from_slice(&[0x00, 0x02]); // operation: Print-Job
    req.extend_from_slice(&1u32.to_be_bytes()); // request-id
    // Operation attributes group tag WITHOUT the 2-byte group version: the
    // Ricoh IPP stack (bsa/1.2) parses strictly — verified against our own
    // capture (CUPS sends `01` then attributes directly) and confirmed live
    // (with group version the printer answers 0x0400 client-error-bad-request).
    req.push(0x01);
    push_attr(&mut req, 0x47, "attributes-charset", b"utf-8");
    push_attr(&mut req, 0x48, "attributes-natural-language", b"en");
    push_attr(&mut req, 0x45, "printer-uri", printer_uri.as_bytes());
    push_attr(&mut req, 0x42, "requesting-user-name", user.as_bytes());
    push_attr(&mut req, 0x42, "job-name", title.as_bytes());
    push_attr_int(&mut req, 0x21, "job-knowledge-bytes", pwg.len() as u32);
    push_attr(&mut req, 0x49, "document-format", b"image/pwg-raster");
    req.push(0x03); // end-of-attributes
    req.extend_from_slice(&pwg);

    // 3) Single HTTP POST — no Expect: 100-continue, Connection: close.
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}:{port}\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        req.len()
    );

    let t0 = Instant::now();
    let addr = (host.as_str(), port);
    let mut stream = match TcpStream::connect(addr) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("fastipp: connect to {addr:?} failed: {e}");
            return ExitCode::from(1);
        }
    };
    stream.set_read_timeout(Some(Duration::from_secs(60))).ok();
    if let Err(e) = stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(&req)) {
        eprintln!("fastipp: send failed: {e}");
        return ExitCode::from(1);
    }
    let mut resp: Vec<u8> = Vec::new();
    let _ = stream.read_to_end(&mut resp);
    let elapsed = t0.elapsed();

    // Parse IPP response status (skip HTTP headers; status = bytes 2..4 of IPP body).
    let status = resp
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .and_then(|p| {
            let off = p + 4;
            resp.len().checked_sub(off + 4).map(|_| {
                u16::from_be_bytes([resp[off + 2], resp[off + 3]])
            })
        })
        .unwrap_or(0xFFFF);

    eprintln!(
        "fastipp: sent {} bytes PWG raster to {host}:{port}{path}, printer status {status:#06x}, took {:.2} s",
        pwg.len(),
        elapsed.as_secs_f64()
    );
    if status == 0x0000 {
        ExitCode::SUCCESS
    } else {
        eprintln!("fastipp: printer returned IPP error status");
        ExitCode::from(1)
    }
}

/// Append one IPP attribute (tag, name, value) — no language sub-field.
fn push_attr(req: &mut Vec<u8>, tag: u8, name: &str, value: &[u8]) {
    req.push(tag);
    req.extend_from_slice(&(name.len() as u16).to_be_bytes());
    req.extend_from_slice(name.as_bytes());
    req.extend_from_slice(&(value.len() as u16).to_be_bytes());
    req.extend_from_slice(value);
}

/// Append one IPP integer attribute.
fn push_attr_int(req: &mut Vec<u8>, tag: u8, name: &str, value: u32) {
    req.push(tag);
    req.extend_from_slice(&(name.len() as u16).to_be_bytes());
    req.extend_from_slice(name.as_bytes());
    req.extend_from_slice(&4u16.to_be_bytes());
    req.extend_from_slice(&value.to_be_bytes());
}

/// Resolve target from DEVICE_URI (fastipp://host:port/path).
/// Returns (host, port, request-path, ipp printer-uri). No fallbacks: a
/// misconfigured queue must fail loudly instead of printing to the wrong host.
fn target_from_device_uri() -> Option<(String, u16, String, String)> {
    let uri = std::env::var("DEVICE_URI").ok()?;
    let rest = uri.strip_prefix("fastipp://")?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return None;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse().ok()?),
        None => (authority.to_string(), 631),
    };
    let printer_uri = format!("ipp://{authority}{path}");
    Some((host, port, path.to_string(), printer_uri))
}
