//! ZIP, Office and PDF editing, downloader and LAN share.
use serde_json::json;
use std::{fs, io::{self, BufRead, Read, Write}, net::TcpListener, path::Path, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}}};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

fn err<E: std::fmt::Display>(e: E) -> io::Error { io::Error::other(e.to_string()) }

/// Rewrites a zip: `change` returns None to drop an entry, Some(None) to keep it, Some(Some(bytes)) to replace it.
fn rewrite(path: &str, add: &[&str], mut change: impl FnMut(&str, &mut dyn FnMut() -> io::Result<Vec<u8>>) -> io::Result<Option<Option<Vec<u8>>>>) -> io::Result<()> {
    let tmp = format!("{path}.tmp~");
    let mut z = ZipArchive::new(fs::File::open(path)?)?;
    let mut w = ZipWriter::new(fs::File::create(&tmp)?);
    let names: Vec<_> = add.iter().filter_map(|p| Path::new(p).file_name()?.to_str()).collect();
    for i in 0..z.len() {
        let name = z.by_index_raw(i)?.name().to_string();
        if names.contains(&name.as_str()) { continue; }
        let action = change(&name, &mut || { let mut v = Vec::new(); z.by_index(i)?.read_to_end(&mut v)?; Ok(v) })?;
        match action {
            Some(None) => w.raw_copy_file(z.by_index_raw(i)?)?,
            Some(Some(v)) => { w.start_file(name, SimpleFileOptions::default())?; w.write_all(&v)?; }
            None => {}
        }
    }
    for (p, n) in add.iter().zip(&names) {
        if !Path::new(p).is_file() { continue; }
        w.start_file(*n, SimpleFileOptions::default())?;
        io::copy(&mut fs::File::open(p)?, &mut w)?;
    }
    w.finish()?;
    fs::rename(tmp, path)
}

pub fn zip_delete(path: &str, entry: &str) -> io::Result<()> { rewrite(path, &[], |n, _| Ok((n != entry).then_some(None))) }
pub fn zip_add(path: &str, files: &str) -> io::Result<()> { rewrite(path, &files.lines().collect::<Vec<_>>(), |_, _| Ok(Some(None))) }

fn tag(name: &str) -> Option<&'static str> {
    if name == "word/document.xml" { Some("w:t") }
    else if name.starts_with("ppt/slides/slide") && name.ends_with(".xml") { Some("a:t") }
    else if name == "xl/sharedStrings.xml" { Some("t") }
    else { None }
}

/// Byte ranges of the text inside every <tag>…</tag>.
fn spans(xml: &str, tag: &str) -> Vec<(usize, usize)> {
    let (open, close) = (format!("<{tag}"), format!("</{tag}>"));
    let mut out = Vec::new();
    for (i, _) in xml.match_indices(&open) {
        let rest = &xml[i + open.len()..];
        if !rest.starts_with(['>', ' ']) { continue; }
        let Some(gt) = rest.find('>') else { continue };
        if rest[..gt].ends_with('/') { continue; }
        let start = i + open.len() + gt + 1;
        if let Some(len) = xml[start..].find(&close) { out.push((start, start + len)); }
    }
    out
}

pub fn office_read(path: &str) -> io::Result<String> {
    let mut z = ZipArchive::new(fs::File::open(path)?)?;
    let mut out = Vec::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i)?;
        let Some(t) = tag(f.name()) else { continue };
        let mut x = String::new();
        f.read_to_string(&mut x)?;
        for (a, b) in spans(&x, t) { out.push(x[a..b].replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")); }
    }
    Ok(json!({"parts": out}).to_string())
}

pub fn office_write(path: &str, parts: &str) -> io::Result<()> {
    let parts: Vec<String> = serde_json::from_str(parts).map_err(err)?;
    let mut next = parts.iter();
    rewrite(path, &[], |name, read| {
        let Some(t) = tag(name) else { return Ok(Some(None)) };
        let x = String::from_utf8(read()?).map_err(err)?;
        let (mut out, mut last) = (String::new(), 0);
        for (a, b) in spans(&x, t) {
            let s = next.next().ok_or_else(|| err("File changed; reopen it"))?;
            out += &x[last..a];
            out += &s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            last = b;
        }
        out += &x[last..];
        Ok(Some(Some(out.into_bytes())))
    })
}

pub fn pdf_edit(path: &str, page: u32, delete: bool) -> io::Result<()> {
    let mut d = lopdf::Document::load(path).map_err(err)?;
    let pages = d.get_pages();
    let id = *pages.get(&page).ok_or_else(|| err("No such page"))?;
    if delete {
        if pages.len() < 2 { return Err(err("Cannot delete the only page")); }
        d.delete_pages(&[page]);
    } else {
        let p = d.get_object_mut(id).and_then(|o| o.as_dict_mut()).map_err(err)?;
        let r = p.get(b"Rotate").and_then(|o| o.as_i64()).unwrap_or(0);
        p.set("Rotate", (r + 90) % 360);
    }
    let tmp = format!("{path}.tmp~");
    d.save(&tmp).map_err(err)?;
    fs::rename(tmp, path)
}

pub fn download(url: &str, dir: &str) -> io::Result<()> {
    let name = url.split(['?', '#']).next().unwrap_or("").rsplit('/').next().unwrap_or("").trim_start_matches('.');
    let dest = Path::new(dir).join(if name.is_empty() { "download" } else { name });
    if dest.exists() { return Err(err("A file with that name already exists")); }
    let part = dest.with_extension("part");
    let mut body = ureq::get(url).call().map_err(err)?.into_reader();
    io::copy(&mut body, &mut fs::File::create(&part)?)?;
    fs::rename(part, dest)
}

static SERVER: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

pub fn stop() { if let Some(f) = SERVER.lock().unwrap().take() { f.store(true, Ordering::Relaxed); } }

pub fn share(paths: &str, ip: &str) -> io::Result<String> {
    stop();
    let files: Arc<Vec<String>> = Arc::new(paths.lines().filter(|p| Path::new(p).is_file()).map(String::from).collect());
    let mut rnd = [0u8; 6];
    fs::File::open("/dev/urandom")?.read_exact(&mut rnd)?;
    let key: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
    let server = TcpListener::bind("0.0.0.0:0")?;
    server.set_nonblocking(true)?;
    let url = format!("http://{ip}:{}/{key}", server.local_addr()?.port());
    let off = Arc::new(AtomicBool::new(false));
    *SERVER.lock().unwrap() = Some(off.clone());
    std::thread::spawn(move || while !off.load(Ordering::Relaxed) {
        let Ok((c, _)) = server.accept() else { std::thread::sleep(std::time::Duration::from_millis(200)); continue };
        let (files, key) = (files.clone(), key.clone());
        std::thread::spawn(move || serve(c, &key, &files));
    });
    Ok(json!({"url": url}).to_string())
}

fn serve(mut c: std::net::TcpStream, key: &str, files: &[String]) -> io::Result<()> {
    c.set_nonblocking(false)?;
    c.set_read_timeout(Some(std::time::Duration::from_secs(15)))?;
    let mut line = String::new();
    io::BufReader::new(&c).read_line(&mut line)?;
    let path = line.split(' ').nth(1).unwrap_or("");
    let Some(rest) = path.strip_prefix('/').and_then(|p| p.strip_prefix(key)) else { return Ok(()) };
    let name = |p: &str| Path::new(p).file_name().unwrap_or_default().to_string_lossy().replace(['<', '>', '"', '&', '\r', '\n'], "_");
    if rest.is_empty() {
        write!(c, "HTTP/1.0 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\r\n")?;
        for (i, p) in files.iter().enumerate() { write!(c, "<p><a href=\"/{key}/{i}\" download=\"{n}\">{n}</a>", n = name(p))?; }
    } else if let Some(p) = rest.trim_start_matches('/').parse::<usize>().ok().and_then(|i| files.get(i)) {
        let mut f = fs::File::open(p)?;
        write!(c, "HTTP/1.0 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment\r\nContent-Length: {}\r\n\r\n", f.metadata()?.len())?;
        io::copy(&mut f, &mut c)?;
    }
    Ok(())
}
