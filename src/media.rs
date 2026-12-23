//! V1-5 media. Peer images are decoded here, in Rust, with hard caps, stripped of metadata and re-encoded
//! as plain PNG before the webview ever sees a byte. PDFs are never rendered: a bounded scanner in a
//! short-lived child process produces a metadata card. Transfer is chunked with a verified length and digest.
use super::*;
use ring::digest::{SHA256, digest};
use std::{
    io::{Cursor, Read, Write},
    panic::{AssertUnwindSafe, catch_unwind},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

/// Largest accepted file, in either direction.
pub const MAX_BYTES: usize = 2 << 20;
pub const MAX_DIM: u32 = 4096;
const MAX_PIXELS: u64 = 4096 * 4096;
/// Raw bytes per wire chunk: 40,000 become 53,336 base64 characters, well inside the 64 KiB frame.
pub const CHUNK: usize = 40_000;
const DISPLAY: u32 = 1280;
const DISPLAY_BYTES: usize = 700 * 1024;
const THUMB: u32 = 160;
/// Leaves headroom under the inbound cap so our own images always pass our own gate.
const SEND_BYTES: usize = 1536 * 1024;
const PROBE_FLAG: &str = "--kl-media-probe";
const PROBE_SECONDS: u64 = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Png,
    Jpeg,
    Webp,
    Pdf,
}
/// Identifies a file by its leading bytes only. The extension and any claimed type are never consulted.
pub fn sniff(b: &[u8]) -> Option<Kind> {
    if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some(Kind::Png)
    } else if b.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(Kind::Jpeg)
    } else if b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some(Kind::Webp)
    } else if b.starts_with(b"%PDF-") {
        Some(Kind::Pdf)
    } else {
        None
    }
}
pub fn sha256(b: &[u8]) -> String {
    hex::encode(digest(&SHA256, b))
}

#[derive(Clone)]
struct Raster {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}
/// What the pipeline hands to the window. Raw peer bytes are gone by the time this exists.
#[derive(Debug)]
pub struct Clean {
    pub w: u32,
    pub h: u32,
    pub from: &'static str,
    /// Metadata kinds that were present in the original and are not in the output.
    pub removed: Vec<&'static str>,
    pub display: Vec<u8>,
    pub thumb: Vec<u8>,
    pub sha256: String,
    pub bytes: usize,
}

fn dims_ok(w: u32, h: u32) -> Result<()> {
    ensure!(w > 0 && h > 0, "empty image");
    ensure!(
        w <= MAX_DIM && h <= MAX_DIM && u64::from(w) * u64::from(h) <= MAX_PIXELS,
        "dimensions too large"
    );
    Ok(())
}
fn gray(v: u8) -> [u8; 4] {
    [v, v, v, 255]
}
fn decode_png(b: &[u8]) -> Result<(Raster, Vec<&'static str>)> {
    let mut d = png::Decoder::new_with_limits(Cursor::new(b), png::Limits { bytes: 96 << 20 });
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = d.read_info().map_err(|_| anyhow!("malformed png"))?;
    let (w, h) = (r.info().width, r.info().height);
    dims_ok(w, h)?;
    let mut removed = vec![];
    let i = r.info();
    if i.exif_metadata.is_some() {
        removed.push("exif");
    }
    if !i.uncompressed_latin1_text.is_empty() || !i.compressed_latin1_text.is_empty() || !i.utf8_text.is_empty() {
        removed.push("text");
    }
    let mut buf = vec![0; r.output_buffer_size().ok_or(anyhow!("image too large"))?];
    let f = r.next_frame(&mut buf).map_err(|_| anyhow!("malformed png"))?;
    ensure!(f.width == w && f.height == h && f.bit_depth == png::BitDepth::Eight, "unsupported png");
    buf.truncate(f.buffer_size());
    let px = (w * h) as usize;
    let mut rgba = Vec::with_capacity(px * 4);
    match f.color_type {
        png::ColorType::Rgba => rgba = buf,
        png::ColorType::Rgb => buf.chunks_exact(3).for_each(|p| rgba.extend_from_slice(&[p[0], p[1], p[2], 255])),
        png::ColorType::Grayscale => buf.iter().for_each(|v| rgba.extend_from_slice(&gray(*v))),
        png::ColorType::GrayscaleAlpha => buf.chunks_exact(2).for_each(|p| rgba.extend_from_slice(&[p[0], p[0], p[0], p[1]])),
        png::ColorType::Indexed => bail!("unsupported png"),
    }
    ensure!(rgba.len() == px * 4, "malformed png");
    Ok((Raster { w, h, rgba }, removed))
}
/// Orientation tag (1 to 8) and whether a GPS block is present, read from raw EXIF bytes.
fn exif_facts(exif: &[u8]) -> (u16, bool) {
    let t = exif.strip_prefix(b"Exif\0\0").unwrap_or(exif);
    let le = match t.get(..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return (1, false),
    };
    let u16_at = |o: usize| t.get(o..o + 2).map(|v| if le { u16::from_le_bytes([v[0], v[1]]) } else { u16::from_be_bytes([v[0], v[1]]) });
    let u32_at = |o: usize| t.get(o..o + 4).map(|v| if le { u32::from_le_bytes([v[0], v[1], v[2], v[3]]) } else { u32::from_be_bytes([v[0], v[1], v[2], v[3]]) });
    let (mut orientation, mut gps) = (1, false);
    if let Some(ifd) = u32_at(4).map(|o| o as usize)
        && let Some(n) = u16_at(ifd)
    {
        for i in 0..usize::from(n.min(64)) {
            let e = ifd + 2 + i * 12;
            match u16_at(e) {
                Some(0x0112) => orientation = u16_at(e + 8).filter(|v| (1..=8).contains(v)).unwrap_or(1),
                Some(0x8825) => gps = true,
                _ => {}
            }
        }
    }
    (orientation, gps)
}
fn decode_jpeg(b: &[u8]) -> Result<(Raster, Vec<&'static str>)> {
    use zune_jpeg::{
        JpegDecoder,
        zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions},
    };
    let opts = DecoderOptions::default()
        .set_max_width(MAX_DIM as usize)
        .set_max_height(MAX_DIM as usize)
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut d = JpegDecoder::new_with_options(ZCursor::new(b), opts);
    d.decode_headers().map_err(|_| anyhow!("malformed jpeg"))?;
    let info = d.info().ok_or(anyhow!("malformed jpeg"))?;
    let (w, h) = (u32::from(info.width), u32::from(info.height));
    dims_ok(w, h)?;
    let mut removed = vec![];
    let mut orientation = 1;
    if let Some(exif) = d.exif() {
        let (o, gps) = exif_facts(exif);
        orientation = o;
        removed.push("exif");
        if gps {
            removed.push("gps");
        }
    }
    if d.xmp().is_some() {
        removed.push("xmp");
    }
    let px = d.decode().map_err(|_| anyhow!("malformed jpeg"))?;
    ensure!(px.len() == (w * h * 3) as usize, "malformed jpeg");
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    px.chunks_exact(3).for_each(|p| rgba.extend_from_slice(&[p[0], p[1], p[2], 255]));
    Ok((orient(Raster { w, h, rgba }, orientation), removed))
}
fn decode_webp(b: &[u8]) -> Result<(Raster, Vec<&'static str>)> {
    let mut d = image_webp::WebPDecoder::new(Cursor::new(b)).map_err(|_| anyhow!("malformed webp"))?;
    d.set_memory_limit(96 << 20);
    let (w, h) = d.dimensions();
    dims_ok(w, h)?;
    let mut removed = vec![];
    if d.exif_metadata().ok().flatten().is_some() {
        removed.push("exif");
    }
    if d.xmp_metadata().ok().flatten().is_some() {
        removed.push("xmp");
    }
    let alpha = d.has_alpha();
    let mut buf = vec![0; d.output_buffer_size().ok_or(anyhow!("image too large"))?];
    d.read_image(&mut buf).map_err(|_| anyhow!("malformed webp"))?;
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    if alpha {
        rgba = buf;
    } else {
        buf.chunks_exact(3).for_each(|p| rgba.extend_from_slice(&[p[0], p[1], p[2], 255]));
    }
    ensure!(rgba.len() == (w * h * 4) as usize, "malformed webp");
    Ok((Raster { w, h, rgba }, removed))
}
/// Applies an EXIF orientation so photos stay upright after the tag itself is dropped.
fn orient(r: Raster, o: u16) -> Raster {
    if o == 1 {
        return r;
    }
    let (w, h) = (r.w as usize, r.h as usize);
    let swap = o >= 5;
    let (nw, nh) = if swap { (h, w) } else { (w, h) };
    let mut out = vec![0; r.rgba.len()];
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = match o {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (h - 1 - y, x),
                7 => (h - 1 - y, w - 1 - x),
                _ => (y, w - 1 - x),
            };
            let (s, d) = ((y * w + x) * 4, (dy * nw + dx) * 4);
            out[d..d + 4].copy_from_slice(&r.rgba[s..s + 4]);
        }
    }
    Raster { w: nw as u32, h: nh as u32, rgba: out }
}
fn decode(b: &[u8]) -> Result<(Raster, &'static str, Vec<&'static str>)> {
    ensure!(!b.is_empty() && b.len() <= MAX_BYTES, "file too large");
    // A decoder bug must never take the daemon down.
    catch_unwind(AssertUnwindSafe(|| match sniff(b) {
        Some(Kind::Png) => decode_png(b).map(|(r, m)| (r, "png", m)),
        Some(Kind::Jpeg) => decode_jpeg(b).map(|(r, m)| (r, "jpeg", m)),
        Some(Kind::Webp) => decode_webp(b).map(|(r, m)| (r, "webp", m)),
        _ => bail!("not an allowed image type"),
    }))
    .unwrap_or_else(|_| bail!("decoder fault"))
}
/// Area-average downscale so the longest edge is at most `max`.
fn fit(r: &Raster, max: u32) -> Raster {
    if r.w <= max && r.h <= max {
        return r.clone();
    }
    let s = f64::from(max) / f64::from(r.w.max(r.h));
    let (nw, nh) = (((f64::from(r.w) * s).round() as u32).max(1), ((f64::from(r.h) * s).round() as u32).max(1));
    let mut out = Vec::with_capacity((nw * nh * 4) as usize);
    for y in 0..nh {
        let (y0, y1) = ((u64::from(y) * u64::from(r.h) / u64::from(nh)) as usize, (((u64::from(y) + 1) * u64::from(r.h)).div_ceil(u64::from(nh)) as usize).min(r.h as usize));
        for x in 0..nw {
            let (x0, x1) = ((u64::from(x) * u64::from(r.w) / u64::from(nw)) as usize, (((u64::from(x) + 1) * u64::from(r.w)).div_ceil(u64::from(nw)) as usize).min(r.w as usize));
            let mut acc = [0u32; 4];
            for sy in y0..y1.max(y0 + 1) {
                for sx in x0..x1.max(x0 + 1) {
                    let i = (sy * r.w as usize + sx) * 4;
                    for (c, a) in acc.iter_mut().enumerate() {
                        *a += u32::from(r.rgba[i + c]);
                    }
                }
            }
            let n = ((y1.max(y0 + 1) - y0) * (x1.max(x0 + 1) - x0)) as u32;
            out.extend(acc.iter().map(|v| (v / n) as u8));
        }
    }
    Raster { w: nw, h: nh, rgba: out }
}
/// Plain PNG: header, pixel data, end marker. No text, profile, EXIF or any other chunk can survive this.
fn encode(r: &Raster) -> Result<Vec<u8>> {
    let opaque = r.rgba.chunks_exact(4).all(|p| p[3] == 255);
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, r.w, r.h);
        e.set_depth(png::BitDepth::Eight);
        e.set_compression(png::Compression::Fast);
        let mut w = if opaque {
            e.set_color(png::ColorType::Rgb);
            e.write_header()?
        } else {
            e.set_color(png::ColorType::Rgba);
            e.write_header()?
        };
        if opaque {
            let rgb: Vec<u8> = r.rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
            w.write_image_data(&rgb)?;
        } else {
            w.write_image_data(&r.rgba)?;
        }
        w.finish()?;
    }
    Ok(out)
}
/// Digests of the pictures that `data_url` made for the page, newest last.
static MADE: Mutex<std::collections::VecDeque<String>> = Mutex::new(std::collections::VecDeque::new());
/// The gate between this program and the page. Every answer to the window goes through it, so a new feature cannot
/// forget it: a picture passes only if `data_url` made it. Anything else is dropped and never decoded here, because a
/// small text can hold a very large picture. The page's side of the rule is `picture` in `desktop/ui/kit.js`, the only
/// place that shows one, and it takes nothing else.
pub fn for_page(mut v: Value) -> Value {
    fn walk(v: &mut Value) {
        match v {
            Value::String(s) if s.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("data:")) && s.get(..11).is_some_and(|p| p.eq_ignore_ascii_case("data:image/")) => {
                let made = s.strip_prefix(PNG_URL).and_then(|b| unb64(b).ok()).filter(|b| MADE.lock().unwrap().contains(&sha256(b)));
                if made.is_none() {
                    s.clear();
                }
            }
            Value::Array(a) => a.iter_mut().for_each(walk),
            Value::Object(o) => o.values_mut().for_each(walk),
            _ => {}
        }
    }
    walk(&mut v);
    v
}
const PNG_URL: &str = "data:image/png;base64,";
/// A picture from outside, in base64, as one the page may show.
pub fn rebuilt(b: &str) -> Result<String> {
    Ok(data_url(&sanitize(&unb64(b)?)?.display))
}
/// A picture the owner picked for an AI tool: rebuilt like any other, at its own size when that fits.
fn attachment(b: &str) -> Result<String> {
    let (r, _, _) = decode(&unb64(b)?)?;
    Ok(data_url(&shrink_to(&r, r.w.max(r.h).min(2048), 768 * 1024, 64)?.0))
}
fn shrink_to(r: &Raster, mut edge: u32, cap: usize, floor: u32) -> Result<(Vec<u8>, Raster)> {
    loop {
        let fitted = fit(r, edge);
        let out = encode(&fitted)?;
        if out.len() <= cap || edge <= floor {
            ensure!(out.len() <= cap, "image will not fit");
            return Ok((out, fitted));
        }
        edge = (edge * 3 / 4).max(floor);
    }
}
fn clean_from(r: &Raster, from: &'static str, removed: Vec<&'static str>, input: &[u8]) -> Result<Clean> {
    let (display, _) = shrink_to(r, DISPLAY, DISPLAY_BYTES, THUMB)?;
    let thumb = encode(&fit(r, THUMB))?;
    Ok(Clean { w: r.w, h: r.h, from, removed, display, thumb, sha256: sha256(input), bytes: input.len() })
}
/// Inbound: untrusted bytes in, display PNG and thumbnail out. The input is not kept.
pub fn sanitize(b: &[u8]) -> Result<Clean> {
    let (r, from, removed) = decode(b)?;
    clean_from(&r, from, removed, b)
}
/// Outbound: strips metadata by re-encoding, shrinks until it fits the send cap, and returns the exact bytes to send.
pub fn clean_for_send(b: &[u8]) -> Result<(Vec<u8>, Clean)> {
    let (r, from, removed) = decode(b)?;
    // The owner previews the dimensions and pixels that will actually be sent.
    let (png, sent) = shrink_to(&r, r.w.max(r.h), SEND_BYTES, 64)?;
    drop(r);
    let mut c = clean_from(&sent, from, removed, b)?;
    c.sha256 = sha256(&png);
    c.bytes = png.len();
    Ok((png, c))
}
/// Only for what `encode` wrote, now or before it went into our own sealed store. The gate lets these through.
fn data_url(png: &[u8]) -> String {
    let digest = sha256(png);
    let mut made = MADE.lock().unwrap();
    made.retain(|d| *d != digest);
    if made.len() >= 4096 {
        made.pop_front();
    }
    made.push_back(digest);
    drop(made);
    format!("{PNG_URL}{}", b64(png))
}

// ---------- PDF metadata card ----------

#[derive(Clone, Debug, PartialEq)]
pub struct PdfCard {
    pub pages: Option<u32>,
    pub title: Option<String>,
    /// Active-content markers found (javascript, launch, and so on). Only a warning; nothing is run.
    pub flags: Vec<String>,
    pub size: usize,
    pub sha256: String,
}
fn name_at(b: &[u8], i: usize) -> &[u8] {
    let end = b[i..].iter().take(20).position(|c| !c.is_ascii_alphanumeric()).map_or((i + 20).min(b.len()), |n| i + n);
    &b[i..end]
}
fn pdf_string(b: &[u8], mut i: usize) -> Option<String> {
    let start = i;
    while i < b.len() && i - start < 8 && b[i].is_ascii_whitespace() {
        i += 1;
    }
    let mut raw = Vec::new();
    match *b.get(i)? {
        b'(' => {
            let (mut depth, mut j) = (1, i + 1);
            while j < b.len() && j - i < 600 && depth > 0 {
                match b[j] {
                    b'\\' => {
                        j += 1;
                        if let Some(c) = b.get(j) {
                            raw.push(match c {
                                b'n' => b' ',
                                b'r' | b't' => b' ',
                                other => *other,
                            })
                        }
                    }
                    b'(' => {
                        depth += 1;
                        raw.push(b'(')
                    }
                    b')' => {
                        depth -= 1;
                        if depth > 0 {
                            raw.push(b')')
                        }
                    }
                    c => raw.push(c),
                }
                j += 1;
            }
        }
        b'<' if b.get(i + 1) != Some(&b'<') => {
            let hex: Vec<u8> = b[i + 1..].iter().take(1200).take_while(|c| **c != b'>').copied().filter(u8::is_ascii_hexdigit).collect();
            raw = hex.chunks(2).filter(|c| c.len() == 2).filter_map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect();
        }
        _ => return None,
    }
    let text: String = if raw.starts_with(&[0xfe, 0xff]) {
        char::decode_utf16(raw[2..].chunks_exact(2).map(|p| u16::from_be_bytes([p[0], p[1]]))).map(|c| c.unwrap_or('\u{fffd}')).collect()
    } else {
        raw.iter().map(|c| char::from(*c)).collect()
    };
    let text = plain(&text, 100);
    (!text.is_empty()).then_some(text)
}
/// Printable text only: no controls, direction marks or invisibles, collapsed spaces, at most `max` characters.
pub fn plain(s: &str, max: usize) -> String {
    let kept: String = s
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !review::hidden(*c))
        .collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}
/// One linear pass, no recursion, no allocation that grows with object count. Runs only in the probe child.
fn scan_pdf(b: &[u8]) -> Value {
    if !(b.starts_with(b"%PDF-1.") || b.starts_with(b"%PDF-2.")) {
        return json!({"ok":false});
    }
    let (mut pages, mut objects, mut title) = (0u64, 0u64, None);
    let (mut objstm, mut flags) = (false, std::collections::BTreeSet::new());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'/' => {
                let n = name_at(b, i + 1);
                match n {
                    b"Type" => {
                        let mut j = i + 5;
                        while j < b.len() && j - i < 64 && b[j].is_ascii_whitespace() {
                            j += 1;
                        }
                        if b.get(j) == Some(&b'/') && name_at(b, j + 1) == b"Page" {
                            pages += 1
                        }
                    }
                    b"Title" if title.is_none() => title = pdf_string(b, i + 6),
                    b"JS" | b"JavaScript" => {
                        flags.insert("javascript");
                    }
                    b"OpenAction" | b"AA" => {
                        flags.insert("auto-action");
                    }
                    b"Launch" => {
                        flags.insert("launch");
                    }
                    b"EmbeddedFile" | b"EmbeddedFiles" => {
                        flags.insert("embedded-file");
                    }
                    b"Encrypt" => {
                        flags.insert("encrypted");
                    }
                    b"URI" => {
                        flags.insert("link");
                    }
                    b"RichMedia" | b"XFA" => {
                        flags.insert("rich-content");
                    }
                    b"ObjStm" => objstm = true,
                    _ => {}
                }
                i += 1 + n.len();
            }
            b'e' if b[i..].starts_with(b"endobj") => {
                objects += 1;
                i += 6;
            }
            _ => i += 1,
        }
    }
    if objects > 100_000 {
        flags.insert("huge-object-count");
    }
    json!({"ok":true,"pages":(pages > 0 && !(objstm && pages == 0)).then_some(pages.min(1_000_000)),"title":title,"flags":flags,"objects":objects})
}
/// Child entry point. Every host binary calls this first; it returns at once unless the probe flag is present.
pub fn probe_child() {
    if std::env::args().nth(1).as_deref() != Some(PROBE_FLAG) {
        return;
    }
    if cfg!(debug_assertions) && std::env::var_os("KL_PROBE_STALL").is_some() {
        loop {
            std::thread::sleep(Duration::from_secs(60));
        }
    }
    let mut input = Vec::new();
    let _ = std::io::stdin().take(MAX_BYTES as u64 + 1).read_to_end(&mut input);
    let out = if input.len() > MAX_BYTES { json!({"ok":false}) } else { scan_pdf(&input) };
    println!("{out}");
    std::process::exit(0);
}
fn probe_exe() -> Result<std::path::PathBuf> {
    match std::env::var_os("KL_MEDIA_PROBE_EXE").filter(|_| cfg!(debug_assertions)) {
        Some(p) => Ok(p.into()),
        None => Ok(std::env::current_exe()?),
    }
}
/// Parses a PDF in a separate process with a hard timeout. Any failure becomes an "unknown" card, never an error.
pub fn pdf_card(b: &[u8]) -> Result<PdfCard> {
    ensure!(sniff(b) == Some(Kind::Pdf) && b.len() <= MAX_BYTES, "not an allowed pdf");
    let mut card = PdfCard { pages: None, title: None, flags: vec![], size: b.len(), sha256: sha256(b) };
    let mut cmd = Command::new(probe_exe()?);
    cmd.arg(PROBE_FLAG).env_clear().stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    if cfg!(debug_assertions)
        && let Some(v) = std::env::var_os("KL_PROBE_STALL")
    {
        cmd.env("KL_PROBE_STALL", v);
    }
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    let Ok(mut child) = cmd.spawn() else { return Ok(card) };
    let mut stdin = child.stdin.take().unwrap();
    let bytes = b.to_vec();
    std::thread::spawn(move || {
        let _ = stdin.write_all(&bytes);
    });
    let mut stdout = child.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = (&mut stdout).take(4096).read_to_end(&mut out);
        out
    });
    let start = Instant::now();
    let finished = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if start.elapsed() < Duration::from_secs(PROBE_SECONDS) => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    if !finished {
        card.flags.push("not-parsed".into());
        return Ok(card);
    }
    let Ok(out) = reader.join() else { return Ok(card) };
    let Ok(v) = outside::json::<Value>(&out) else { return Ok(card) };
    if v["ok"] != true {
        card.flags.push("not-parsed".into());
        return Ok(card);
    }
    card.pages = v["pages"].as_u64().filter(|n| *n <= 1_000_000).map(|n| n as u32);
    card.title = v["title"].as_str().map(|t| plain(t, 100)).filter(|t| !t.is_empty());
    const KNOWN: [&str; 9] = ["javascript", "auto-action", "launch", "embedded-file", "encrypted", "link", "rich-content", "huge-object-count", "not-parsed"];
    card.flags = v["flags"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|f| KNOWN.contains(f)).map(String::from).collect();
    Ok(card)
}

// ---------- manifest and chunks ----------

/// The shelf-visible description of a media blob. The bytes travel separately, in verified chunks.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub sha256: String,
    pub mime: String,
    pub size: u32,
    pub w: u32,
    pub h: u32,
}
impl Manifest {
    pub fn parse(body: &str) -> Result<Self> {
        ensure!(body.len() <= 512, "manifest too large");
        let m: Self = outside::text(body)?;
        m.validate()?;
        Ok(m)
    }
    pub(crate) fn validate(&self) -> Result<()> {
        let m = self;
        ensure!(m.sha256.len() == 64 && m.sha256.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)), "invalid digest");
        ensure!((1..=MAX_BYTES as u32).contains(&m.size), "invalid size");
        match m.mime.as_str() {
            "image/png" | "image/jpeg" | "image/webp" => ensure!((1..=MAX_DIM).contains(&m.w) && (1..=MAX_DIM).contains(&m.h), "invalid dimensions"),
            "application/pdf" => ensure!(m.w == 0 && m.h == 0, "invalid dimensions"),
            _ => bail!("invalid type"),
        }
        Ok(())
    }
    pub fn is_pdf(&self) -> bool {
        self.mime == "application/pdf"
    }
    pub fn chunks(&self) -> u32 {
        (self.size as usize).div_ceil(CHUNK) as u32
    }
}
/// Reassembles chunks in order, refusing anything that does not match the manifest.
pub struct Assembly {
    m: Manifest,
    data: Vec<u8>,
}
impl Assembly {
    pub fn new(m: Manifest) -> Self {
        Self { data: Vec::with_capacity(m.size as usize), m }
    }
    pub fn push(&mut self, index: u32, total: u32, data: &str) -> Result<()> {
        ensure!(total == self.m.chunks() && index as usize * CHUNK == self.data.len(), "chunk out of order");
        let bytes = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, data).map_err(|_| anyhow!("invalid chunk"))?;
        let last = index + 1 == total;
        ensure!(!bytes.is_empty() && bytes.len() <= CHUNK && (last || bytes.len() == CHUNK), "invalid chunk size");
        ensure!(self.data.len() + bytes.len() <= self.m.size as usize, "chunk overruns the manifest");
        self.data.extend_from_slice(&bytes);
        Ok(())
    }
    pub fn finish(self) -> Result<Vec<u8>> {
        ensure!(self.data.len() == self.m.size as usize && sha256(&self.data) == self.m.sha256, "digest mismatch");
        Ok(self.data)
    }
}

// ---------- daemon side: outbox, serving, pulling, owner window ----------

#[derive(Default)]
pub(crate) struct Media {
    /// (peer, item) pairs whose manifest fetch was released; chunks are served only inside this window.
    grants: HashMap<(String, String), (u64, String, String)>,
    held: HashMap<String, Held>,
    pub(crate) queue: Vec<(String, Manifest)>,
    failed: HashMap<String, String>,
}
struct Held {
    blob: Vec<u8>,
    clean: Clean,
    at: u64,
}
impl Media {
    pub(crate) fn grant(&mut self, peer: &str, item: &shelf::Item, epoch: String) {
        let t = now();
        self.grants.retain(|_, (until, ..)| *until > t);
        let key = (peer.into(), item.id.clone());
        if self.grants.len() < 256 || self.grants.contains_key(&key) {
            self.grants.insert(key, (t + 180, item.digest.clone(), epoch));
        }
    }
    fn granted(&self, peer: &str, item: &shelf::Item, epoch: &str) -> bool {
        self.grants.get(&(peer.into(), item.id.clone()))
            .is_some_and(|(until, digest, pairing)| *until > now() && *digest == item.digest && pairing == epoch)
    }
}
fn b64(b: &[u8]) -> String {
    base64::Engine::encode(&base64::engine::general_purpose::STANDARD, b)
}
fn unb64(s: &str) -> Result<Vec<u8>> {
    base64::Engine::decode(&base64::engine::general_purpose::STANDARD, s).map_err(|_| anyhow!("corrupt media"))
}
fn read_picked(path: &str) -> Result<Vec<u8>> {
    let p = Path::new(path);
    ensure!(p.is_absolute(), "choose a file");
    let meta = std::fs::metadata(p)?;
    ensure!(meta.is_file() && meta.len() <= MAX_BYTES as u64, "file too large (2 MiB limit)");
    let mut out = Vec::new();
    std::fs::File::open(p)?.take(MAX_BYTES as u64 + 1).read_to_end(&mut out)?;
    ensure!(out.len() <= MAX_BYTES, "file too large (2 MiB limit)");
    Ok(out)
}
impl State {
    pub(crate) fn serve_chunk(&mut self, peer: &str, key: &str, index: u32) -> Result<(u32, String)> {
        let sha = if let Some(sha) = key.strip_prefix('@') {
            ensure!(sha.len() == 64 && sha.bytes().all(|c| c.is_ascii_hexdigit()), "unavailable");
            ensure!(majlis::may_serve(self, peer, sha), "unavailable");
            sha.to_string()
        } else {
            let item = self.shelf.fetch(key, self.peers[peer].trust)?;
            ensure!(matches!(item.kind, shelf::Kind::Image | shelf::Kind::Pdf), "unavailable");
            ensure!(self.media.granted(peer, item, &self.peers[peer].epoch), "fetch first");
            Manifest::parse(&item.body)?.sha256
        };
        let (_, row) = self.store.media_out(&sha)?.ok_or(anyhow!("unavailable"))?;
        let bytes = unb64(row["bytes"].as_str().unwrap_or_default())?;
        let total = bytes.len().div_ceil(CHUNK) as u32;
        ensure!(index < total, "no such chunk");
        if index == 0 {
            self.store.record("media served", json!([peer, sha]))?;
        }
        let from = index as usize * CHUNK;
        Ok((total, b64(&bytes[from..bytes.len().min(from + CHUNK)])))
    }
    /// Drops outbox blobs nothing refers to: not on the shelf, not staged, not in a live session.
    pub(crate) fn gc_media(&mut self) {
        let mut keep = self.shelf.media_refs();
        keep.extend(majlis::media_list(self).into_iter().filter(|m| m.0).map(|m| m.1));
        keep.extend(self.media.held.values().map(|h| h.clean.sha256.clone()));
        if let Ok(rows) = self.store.media_keys("out") {
            for (k, sha) in rows {
                if !keep.contains(&sha) {
                    let _ = self.store.media_del(k);
                }
            }
        }
    }
    fn media_card(&self, k: u64, peer: &str, t: u64, v: &Value) -> Value {
        let alias = self.peers.get(peer).map_or("you".to_string(), |p| p.alias.clone());
        let thumb = v["thumb"].as_str().and_then(|b| unb64(b).ok()).map(|b| data_url(&b));
        json!({"id":k,"peer":alias,"at":t,"kind":v["kind"],"item":v["item"],"desc":v["desc"],"sha":v["sha"],"size":v["size"],
            "w":v["w"],"h":v["h"],"thumb":thumb,"removed":v["removed"],"pdf":v["pdf"]})
    }
}
/// Receives fully assembled, digest-verified bytes. Images become sanitised PNGs; PDFs become a card.
async fn store_inbound(s: &Shared, peer: &str, item: &str, desc: &str, m: &Manifest, data: Vec<u8>) -> Result<Value> {
    {
        let st = s.lock().unwrap();
        if let Some((k, v)) = st.store.media_in_sha(&m.sha256)? {
            return Ok(st.media_card(k, peer, now(), &v));
        }
    }
    let pdf = m.is_pdf();
    let sha = m.sha256.clone();
    let body = tokio::task::spawn_blocking(move || -> Result<Value> {
        match (sniff(&data), pdf) {
            (Some(Kind::Pdf), true) => {
                let c = pdf_card(&data)?;
                Ok(json!({"kind":"pdf","sha":sha,"size":data.len(),"w":0,"h":0,"bytes":b64(&data),"removed":[],
                    "pdf":{"pages":c.pages,"title":c.title,"flags":c.flags}}))
            }
            (Some(Kind::Png | Kind::Jpeg | Kind::Webp), false) => {
                let c = sanitize(&data)?;
                Ok(json!({"kind":"image","sha":sha,"size":data.len(),"w":c.w,"h":c.h,"display":b64(&c.display),"thumb":b64(&c.thumb),
                    "removed":c.removed,"pdf":null}))
            }
            _ => bail!("content does not match its manifest"),
        }
    })
    .await??;
    let mut body = body;
    body["item"] = json!(item);
    body["desc"] = json!(plain(desc, 192));
    let st = s.lock().unwrap();
    if let Some((k, v)) = st.store.media_in_sha(&m.sha256)? {
        return Ok(st.media_card(k, peer, now(), &v));
    }
    let k = st.store.media_put(peer, "in", &m.sha256, &body)?;
    st.store.record("media received", json!([peer, m.sha256, body["kind"]]))?;
    Ok(st.media_card(k, peer, now(), &body))
}
/// Pulls a published shelf image or PDF: manifest fetch (owner-gated on their side), then verified chunks.
pub(crate) async fn pull(ep: &Endpoint, s: &Shared, peer: &str, id: &str) -> Result<Value> {
    let r = wire::dial(ep, s, &["fetch".into(), peer.into(), id.into()]).await?;
    ensure!(r["kind"] == "artifact", "your friend is away or busy; try again later");
    let item: shelf::Item = serde_json::from_value(r["item"].clone())?;
    ensure!(matches!(item.kind, shelf::Kind::Image | shelf::Kind::Pdf), "not a picture or pdf");
    let m = Manifest::parse(&item.body)?;
    let peer_id = s.lock().unwrap().resolve(peer)?;
    let data = download(ep, s, &peer_id, id, &m).await?;
    store_inbound(s, &peer_id, id, &item.description, &m, data).await
}
async fn download(ep: &Endpoint, s: &Shared, peer: &str, key: &str, m: &Manifest) -> Result<Vec<u8>> {
    m.validate()?;
    let mut asm = Assembly::new(m.clone());
    for i in 0..m.chunks() {
        let r = wire::dial(ep, s, &["chunk".into(), peer.into(), key.into(), i.to_string()]).await?;
        ensure!(r["kind"] == "chunk" && r["index"] == i, "chunk out of order");
        asm.push(i, r["total"].as_u64().unwrap_or(0) as u32, r["data"].as_str().unwrap_or_default())?;
    }
    asm.finish()
}
/// Picture shared inside a live majlis. Any failure is recorded as a short reason and nothing is shown.
pub(crate) async fn pull_majlis(ep: &Endpoint, s: &Shared, peer: &str, m: Manifest) {
    let result = async {
        let data = download(ep, s, peer, &format!("@{}", m.sha256), &m).await?;
        store_inbound(s, peer, "majlis", "", &m, data).await
    }
    .await;
    if let Err(e) = result {
        let mut st = s.lock().unwrap();
        let _ = st.store.security(peer, "media refused", json!({"sha":m.sha256,"why":e.to_string()}));
        if st.media.failed.len() < 32 {
            st.media.failed.insert(m.sha256, e.to_string().chars().take(80).collect());
        }
    }
}
fn lookup(home: &Path) -> Result<Shared> {
    owners().lock().unwrap().get(home).and_then(|w| w.upgrade()).ok_or(anyhow!("offline"))
}
/// Window entry: `media ...` and `voice ...` verbs. Callers gate on the focused main window.
pub async fn window(home: &Path, args: &[String]) -> Result<Value> {
    let s = lookup(home)?;
    let ep = s.lock().unwrap().endpoints.as_ref().unwrap().borrow().clone();
    exec(&ep, &s, args).await
}
pub(crate) async fn exec(ep: &Endpoint, s: &Shared, args: &[String]) -> Result<Value> {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["voice", rest @ ..] => voice::exec(ep, s, rest).await,
        ["media", "list"] => {
            let st = s.lock().unwrap();
            let inbox: Vec<_> = st.store.media_rows("in")?.iter().map(|(k, p, t, v)| st.media_card(*k, p, *t, v)).collect();
            let mut outbox = vec![];
            for (k, p, t, v) in st.store.media_rows("out")? {
                if v["majlis"] != true {
                    outbox.push(st.media_card(k, &p, t, &v));
                }
            }
            Ok(json!({"inbox":inbox,"outbox":outbox}))
        }
        ["media", "view", id] => {
            let v = s.lock().unwrap().store.media_get(id.parse()?, "in")?;
            ensure!(v["kind"] == "image", "not a picture");
            Ok(json!({"display":data_url(&unb64(v["display"].as_str().unwrap_or_default())?),"w":v["w"],"h":v["h"]}))
        }
        ["media", "stage", path, kind @ ("image" | "pdf"), level, id, desc] => {
            let bytes = read_picked(path)?;
            let image = *kind == "image";
            // Decoding and the PDF child both block, so they never run on the daemon's async threads.
            let input = bytes.clone();
            let (blob, mime, w, h, removed, thumb, pdf) = tokio::task::spawn_blocking(move || -> Result<_> {
                if image {
                    let (png, c) = clean_for_send(&input)?;
                    Ok((png, "image/png", c.w, c.h, c.removed.clone(), Some(c.thumb.clone()), None))
                } else {
                    ensure!(sniff(&input) == Some(Kind::Pdf), "not a pdf");
                    let c = pdf_card(&input)?;
                    Ok((input, "application/pdf", 0, 0, vec![], None, Some(json!({"pages":c.pages,"title":c.title,"flags":c.flags}))))
                }
            })
            .await??;
            let warning = if image { "Photo details (EXIF, GPS, text) are removed before sending." } else { "A PDF is sent exactly as it is. It can carry an author name, edit history or hidden text." };
            let sha = sha256(&blob);
            let m = Manifest { sha256: sha.clone(), mime: mime.into(), size: blob.len() as u32, w, h };
            let mut st = s.lock().unwrap();
            if st.store.media_out(&sha)?.is_none() {
                st.store.media_put("", "out", &sha, &json!({"sha":sha,"kind":kind,"mime":mime,"w":w,"h":h,"size":blob.len(),"bytes":b64(&blob),
                    "thumb":thumb.as_ref().map(|t| b64(t)),"removed":removed,"pdf":pdf,"desc":plain(desc,192),"item":id,"majlis":false}))?;
            }
            let staged = st.manage(&["shelf".into(), "add".into(), id.to_string(), kind.to_string(), level.to_string(), desc.to_string(), serde_json::to_string(&m)?]);
            st.gc_media();
            let r = staged?;
            Ok(json!({"item":id,"version":r["epoch"],"preview":{"kind":kind,"thumb":thumb.map(|t| data_url(&t)),"w":w,"h":h,"bytesIn":bytes.len(),
                "bytesOut":blob.len(),"sha":sha,"removed":removed,"pdf":pdf,"warning":warning,"level":level,"description":desc}}))
        }
        ["media", "clean", data] => {
            let data = data.to_string();
            Ok(json!(tokio::task::spawn_blocking(move || attachment(&data)).await??))
        }
        ["media", "pull", peer, id] => pull(ep, s, peer, id).await,
        // The friend's published listing, for the "Get" buttons. Descriptions are shown as plain text only.
        ["media", "browse", peer] => {
            let r = wire::dial(ep, s, &["query".into(), peer.to_string(), String::new()]).await?;
            Ok(json!(r["items"].as_array().into_iter().flatten().take(50).map(|h| json!({"id":h["id"],"description":h["description"]})).collect::<Vec<_>>()))
        }
        ["media", "unshelve", id] => {
            let mut st = s.lock().unwrap();
            let r = st.manage(&["shelf".into(), "rm".into(), id.to_string()]);
            st.gc_media();
            r.map(|_| json!(true))
        }
        ["media", "save", id, folder, "confirm"] => {
            let st = s.lock().unwrap();
            let v = st.store.media_get(id.parse()?, "in")?;
            ensure!(v["kind"] == "pdf", "only a pdf can be saved");
            let dir = Path::new(folder);
            ensure!(dir.is_absolute() && dir.is_dir(), "choose a folder");
            let sha = v["sha"].as_str().unwrap_or_default();
            let path = dir.join(format!("kinlink-{}.pdf", &sha[..12.min(sha.len())]));
            std::fs::OpenOptions::new().write(true).create_new(true).open(&path)?.write_all(&unb64(v["bytes"].as_str().unwrap_or_default())?)?;
            st.store.record("pdf saved to disk", json!({"sha":sha}))?;
            Ok(json!({"path":path.to_string_lossy()}))
        }
        ["media", "delete", id] => {
            let st = s.lock().unwrap();
            let k = id.parse()?;
            if let Ok(v) = st.store.media_get(k, "out") {
                ensure!(!st.shelf.media_refs().contains(&v["sha"].as_str().unwrap_or_default().to_string()), "remove it from the shelf first");
            }
            st.store.media_del(k)?;
            Ok(json!(true))
        }
        ["media", "hold", path] => {
            let input = read_picked(path)?;
            let (blob, clean) = tokio::task::spawn_blocking(move || clean_for_send(&input)).await??;
            let mut st = s.lock().unwrap();
            let now_t = now();
            st.media.held.retain(|_, h| now_t < h.at + 600);
            ensure!(st.media.held.len() < 4, "too many previews");
            let token = hex::encode(&random()[..16]);
            let out = json!({"token":token,"thumb":data_url(&clean.thumb),"w":clean.w,"h":clean.h,"bytesOut":blob.len(),"removed":clean.removed,"sha":clean.sha256});
            st.media.held.insert(token, Held { blob, clean, at: now_t });
            Ok(out)
        }
        ["media", "discard", token] => Ok(json!(s.lock().unwrap().media.held.remove(*token).is_some())),
        ["media", "attach", nonce, token] => {
            let (peer, epoch, event) = {
                let mut st = s.lock().unwrap();
                let h = st.media.held.remove(*token).ok_or(anyhow!("preview first"))?;
                ensure!(now() < h.at + 600, "preview expired");
                let m = Manifest { sha256: h.clean.sha256.clone(), mime: "image/png".into(), size: h.blob.len() as u32, w: h.clean.w, h: h.clean.h };
                if st.store.media_out(&m.sha256)?.is_none() {
                    st.store.media_put("", "out", &m.sha256, &json!({"sha":m.sha256,"kind":"image","mime":"image/png","w":m.w,"h":m.h,"size":m.size,"bytes":b64(&h.blob),
                        "thumb":b64(&h.clean.thumb),"removed":h.clean.removed,"pdf":null,"desc":"","item":"majlis","majlis":true}))?;
                }
                match majlis::attach(&mut st, nonce, &m) {
                    Ok(v) => v,
                    Err(e) => {
                        st.gc_media();
                        return Err(e);
                    }
                }
            };
            majlis::send(ep, s, peer, epoch, event).await?;
            Ok(json!(true))
        }
        ["media", "session"] => {
            let st = s.lock().unwrap();
            let mut out = vec![];
            for (mine, sha, peer) in majlis::media_list(&st) {
                let row = if mine { st.store.media_out(&sha)? } else { st.store.media_in_sha(&sha)? };
                let alias = st.peers.get(&peer).map_or(String::new(), |p| p.alias.clone());
                out.push(match row {
                    Some((k, v)) => json!({"mine":mine,"sha":sha,"peer":alias,"state":"ready","id":k,"w":v["w"],"h":v["h"],
                        "thumb":v["thumb"].as_str().and_then(|b| unb64(b).ok()).map(|b| data_url(&b)),"removed":v["removed"]}),
                    None => json!({"mine":mine,"sha":sha,"peer":alias,"state":if st.media.failed.contains_key(&sha) { "refused" } else { "pending" },
                        "why":st.media.failed.get(&sha)}),
                });
            }
            Ok(json!(out))
        }
        _ => bail!("invalid media command"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn png(w: u32, h: u32, fill: u8) -> Vec<u8> {
        encode(&Raster { w, h, rgba: vec![fill; (w * h * 4) as usize] }).unwrap()
    }
    #[test]
    fn fetch_is_bound_to_the_released_content_and_pairing() {
        let mut media = Media::default();
        let mut item = shelf::Item {
            id: "photo".into(), description: "Photo".into(), kind: shelf::Kind::Image,
            level: Trust::Friend, version: 1, digest: "first".into(), body: String::new(),
        };
        media.grant("sam", &item, "one".into());
        assert!(media.granted("sam", &item, "one"));
        assert!(!media.granted("sam", &item, "two"));
        item.digest = "replacement".into();
        assert!(!media.granted("sam", &item, "one"));
    }
    #[test]
    fn magic_decides_not_the_name() {
        assert_eq!(sniff(&png(2, 2, 9)), Some(Kind::Png));
        assert_eq!(sniff(b"%PDF-1.7\n"), Some(Kind::Pdf));
        assert_eq!(sniff(b"<svg onload=alert(1)>"), None);
        assert_eq!(sniff(b"GIF89a"), None);
        assert_eq!(sniff(b"\n%PDF-1.4"), None, "leading junk is not a pdf");
    }
    #[test]
    fn pipeline_outputs_plain_png_and_bounds_size() {
        let c = sanitize(&png(300, 200, 77)).unwrap();
        assert_eq!((c.w, c.h, c.from), (300, 200, "png"));
        assert!(sniff(&c.display) == Some(Kind::Png) && c.thumb.len() < c.display.len() + 4000);
        // Only these chunks may exist in what the window gets.
        let mut i = 8;
        let mut names = vec![];
        while i + 8 <= c.display.len() {
            let n = u32::from_be_bytes(c.display[i..i + 4].try_into().unwrap()) as usize;
            names.push(String::from_utf8_lossy(&c.display[i + 4..i + 8]).to_string());
            i += 12 + n;
        }
        assert_eq!(names, ["IHDR", "IDAT", "IEND"]);
    }
    #[test]
    fn rejects_oversize_dimensions_without_decoding() {
        let mut big = png(8, 8, 1);
        // Patch IHDR width to 60000 and refresh its CRC so only the cap can refuse it.
        big[16..20].copy_from_slice(&60000u32.to_be_bytes());
        let crc = crc32(&big[12..29]);
        big[29..33].copy_from_slice(&crc.to_be_bytes());
        assert!(sanitize(&big).unwrap_err().to_string().contains("dimensions"));
    }
    fn crc32(data: &[u8]) -> u32 {
        !data.iter().fold(0xffff_ffffu32, |c, b| (0..8).fold(c ^ u32::from(*b), |c, _| if c & 1 == 1 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 }))
    }
    #[test]
    fn rejects_garbage_truncation_and_big_files() {
        assert!(sanitize(b"not an image").is_err());
        let p = png(64, 64, 3);
        assert!(sanitize(&p[..p.len() / 2]).is_err());
        assert!(sanitize(&vec![0u8; MAX_BYTES + 1]).is_err());
    }
    #[test]
    fn trailing_bytes_do_not_survive() {
        let mut p = png(10, 10, 5);
        p.extend_from_slice(b"PK\x03\x04<script>alert(1)</script>%PDF-1.4");
        let c = sanitize(&p).unwrap();
        let hay = String::from_utf8_lossy(&c.display).to_string();
        assert!(!hay.contains("PK\u{3}") && !hay.contains("<script") && !hay.contains("%PDF"));
    }
    #[test]
    fn exif_orientation_and_gps_are_read() {
        // Big-endian TIFF: IFD0 has Orientation=6 and a GPS pointer.
        let mut t = b"MM\0\x2a\0\0\0\x08".to_vec();
        t.extend([0, 2]);
        t.extend([0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0]);
        t.extend([0x88, 0x25, 0, 4, 0, 0, 0, 1, 0, 0, 0, 0x30]);
        assert_eq!(exif_facts(&t), (6, true));
        assert_eq!(exif_facts(b"junk"), (1, false));
    }
    #[test]
    fn orientation_rotates() {
        let r = Raster { w: 2, h: 1, rgba: vec![1, 1, 1, 255, 2, 2, 2, 255] };
        let o = orient(r, 6);
        assert_eq!((o.w, o.h), (1, 2));
        assert_eq!(o.rgba[0], 1);
    }
    #[test]
    fn pdf_scanner_counts_pages_and_flags() {
        let pdf = b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R/OpenAction 5 0 R>>endobj\n2 0 obj<</Type/Pages/Count 2>>endobj\n3 0 obj<</Type /Page>>endobj\n4 0 obj<</Type/Page>>endobj\n5 0 obj<</S/JavaScript/JS(app.alert(1))>>endobj\n6 0 obj<</Title(Quarterly \\(draft\\))>>endobj";
        let v = scan_pdf(pdf);
        assert_eq!(v["pages"], 2);
        assert_eq!(v["title"], "Quarterly (draft)");
        let flags: Vec<_> = v["flags"].as_array().unwrap().iter().map(|f| f.as_str().unwrap()).collect();
        assert!(flags.contains(&"javascript") && flags.contains(&"auto-action"));
        assert_eq!(scan_pdf(b"MZ not a pdf")["ok"], false);
    }
    #[test]
    fn pdf_scanner_is_linear_on_hostile_input() {
        let mut bomb = b"%PDF-1.7\n".to_vec();
        for _ in 0..400_000 {
            bomb.extend_from_slice(b"1 0 obj<<>>endobj ");
        }
        bomb.truncate(MAX_BYTES);
        let start = Instant::now();
        let v = scan_pdf(&bomb);
        assert!(start.elapsed() < Duration::from_secs(2), "scan took {:?}", start.elapsed());
        assert_eq!(v["pages"], Value::Null);
        let slashes = [b"%PDF-1.7\n".as_slice(), &b"/Type ".repeat(300_000)].concat();
        let start = Instant::now();
        let _ = scan_pdf(&slashes[..MAX_BYTES.min(slashes.len())]);
        assert!(start.elapsed() < Duration::from_secs(2));
    }
    #[test]
    fn manifest_and_assembly_reject_mismatch() {
        let data = vec![7u8; CHUNK * 2 + 5];
        let m = Manifest { sha256: sha256(&data), mime: "image/png".into(), size: data.len() as u32, w: 4, h: 4 };
        assert_eq!(Manifest::parse(&serde_json::to_string(&m).unwrap()).unwrap(), m);
        let enc = |s: &[u8]| base64::Engine::encode(&base64::engine::general_purpose::STANDARD, s);
        let mut a = Assembly::new(m.clone());
        a.push(0, 3, &enc(&data[..CHUNK])).unwrap();
        assert!(a.push(2, 3, &enc(&data[CHUNK..])).is_err(), "skipped chunk");
        a.push(1, 3, &enc(&data[CHUNK..2 * CHUNK])).unwrap();
        a.push(2, 3, &enc(&data[2 * CHUNK..])).unwrap();
        assert_eq!(a.finish().unwrap(), data);
        let mut a = Assembly::new(m.clone());
        a.push(0, 3, &enc(&vec![8u8; CHUNK])).unwrap();
        a.push(1, 3, &enc(&data[CHUNK..2 * CHUNK])).unwrap();
        a.push(2, 3, &enc(&data[2 * CHUNK..])).unwrap();
        assert!(a.finish().is_err(), "digest mismatch");
        assert!(Assembly::new(m.clone()).push(0, 9, &enc(&data[..CHUNK])).is_err(), "wrong total");
        for bad in [
            r#"{"sha256":"zz","mime":"image/png","size":5,"w":1,"h":1}"#,
            &format!(r#"{{"sha256":"{}","mime":"text/html","size":5,"w":1,"h":1}}"#, "a".repeat(64)),
            &format!(r#"{{"sha256":"{}","mime":"image/png","size":99999999,"w":1,"h":1}}"#, "a".repeat(64)),
            &format!(r#"{{"sha256":"{}","mime":"image/png","size":5,"w":99999,"h":1}}"#, "a".repeat(64)),
        ] {
            assert!(Manifest::parse(bad).is_err());
        }
    }
    /// C2. The gate knows a picture that was saved before a restart, because it comes from our own sealed store.
    #[test]
    fn hardening_c2_saved_pictures_show_after_a_restart() {
        let kept: Vec<String> = (1..=52).map(|i| b64(&sanitize(&png(30, 20, i)).unwrap().thumb)).collect();
        MADE.lock().unwrap().clear();
        let list = json!(kept.iter().map(|b| data_url(&unb64(b).unwrap())).collect::<Vec<_>>());
        // The page asks for the list again and again, and other pictures come in between.
        for i in 0..20 {
            sanitize(&png(8, 8, i)).unwrap();
            for b in &kept {
                data_url(&unb64(b).unwrap());
            }
        }
        assert_eq!(for_page(list.clone()), list);
        assert!(MADE.lock().unwrap().len() < 200, "the same picture is noted once");
    }
    #[test]
    fn plain_strips_invisibles() {
        assert_eq!(plain("a\u{202e}b\u{200b}c\u{2800}\n d", 20), "abc d");
    }
}
