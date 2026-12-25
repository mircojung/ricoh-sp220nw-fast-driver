//! rastertoddst: CUPS filter (application/vnd.cups-raster -> DDST/JBIG1).
//!
//! CUPS filter signature: job-id user title copies options [file]
//! Input is read from fd 0, or from the 6th argument (file) if present.
//! Output (PJL/DDST framing + JBIG1 pages) goes to stdout.

use std::io::Write;
use std::process::ExitCode;

unsafe extern "C" {
    fn raster_next_page(
        fd: i32,
        width: *mut u64,
        height: *mut u64,
        bytes_per_line: *mut u64,
        bits_per_pixel: *mut u32,
        num_colors: *mut u32,
        pixels_out: *mut *mut u8,
    ) -> i32;
    fn encode_jbig_page(
        pixels: *const u8,
        width: u64,
        height: u64,
        bytes_per_line: u64,
        bits_per_pixel: u32,
        num_colors: u32,
        out: *mut *mut u8,
        out_len: *mut usize,
        dotcount: *mut u64,
    ) -> i32;
    fn raster_close();
    fn free(ptr: *mut std::ffi::c_void);
}

const UEL: &[u8] = b"\x1b%-12345X";

fn err(msg: &str) -> ! {
    eprintln!("rastertoddst: {msg}");
    std::process::exit(1);
}

fn run() -> ExitCode {
    // CUPS filter args: [job-id, user, title, copies, options, file?]
    let args: Vec<String> = std::env::args().collect();
    let fd = if args.len() >= 7 {
        let f = std::fs::File::open(&args[6]).unwrap_or_else(|e| {
            eprintln!("rastertoddst: cannot open {}: {e}", args[6]);
            std::process::exit(1);
        });
        let fd = std::os::unix::io::AsRawFd::as_raw_fd(&f);
        std::mem::forget(f); // keep fd open for the C raster reader
        fd
    } else {
        0
    };
    let mut out = std::io::stdout().lock();

    // Job prologue (PJL).
    let _ = out.write_all(UEL);
    let _ = out.write_all(b"@PJL JOB NAME=\"CUPS\"\r\n");
    let _ = out.write_all(b"@PJL SET PAPER=A4\r\n");
    let _ = out.write_all(b"@PJL SET COPIES=1\r\n");
    let _ = out.write_all(b"@PJL SET RESOLUTION=600\r\n@PJL SET COMPRESS=JBIG\r\n@PJL ENTER LANGUAGE=DDST\r\n");
    let _ = out.flush();

    let mut pages = 0u32;
    loop {
        let (mut w, mut h, mut bpl, mut bpp, mut nc, mut pix): (u64, u64, u64, u32, u32, *mut u8) =
            (0, 0, 0, 0, 0, std::ptr::null_mut());
        let rc = unsafe {
            raster_next_page(fd, &mut w, &mut h, &mut bpl, &mut bpp, &mut nc, &mut pix)
        };
        if rc == 0 {
            break; // EOF
        }
        if rc != 1 || pix.is_null() {
            err("raster read failed");
        }
        let (mut blob, mut blob_len, mut dots): (*mut u8, usize, u64) = (std::ptr::null_mut(), 0, 0);
        let enc_rc = unsafe {
            encode_jbig_page(pix, w, h, bpl, bpp, nc, &mut blob, &mut blob_len, &mut dots)
        };
        unsafe { free(pix as *mut std::ffi::c_void) };
        if enc_rc != 0 || blob.is_null() {
            err("JBIG encoding failed");
        }
        // Per-page PJL header, then raw JBIG1, then page end.
        let _ = write!(
            out,
            "@PJL SET DOTCOUNT={dots}\r\n@PJL SET W={w}\r\n@PJL SET H={h}\r\n@PJL SET L={blob_len}\r\n@PJL SET B={}\r\n",
            (w + 7) / 8
        );
        let _ = out.write_all(unsafe { std::slice::from_raw_parts(blob, blob_len) });
        let _ = out.write_all(b"@PJL SET PAGE=END\r\n");
        unsafe { free(blob as *mut std::ffi::c_void) };
        pages += 1;
    }
    unsafe { raster_close() };

    // Job epilogue.
    let _ = out.write_all(b"@PJL EOJ\r\n");
    let _ = out.write_all(UEL);
    let _ = out.flush();
    if pages == 0 {
        eprintln!("rastertoddst: no pages read");
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    run()
}
