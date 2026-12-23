mod edit;
mod home;
use jni::{JNIEnv, objects::{JClass, JString}, sys::jstring};
use serde_json::json;
use std::{fs, io, path::Path};

fn list(dir: &str) -> io::Result<String> {
    let mut v: Vec<(bool, String, u64, u64)> = fs::read_dir(dir)?.flatten().map(|e| {
        let m = e.metadata().ok();
        let d = m.as_ref().is_some_and(|m| m.is_dir());
        let n = e.file_name().to_string_lossy().into_owned();
        let s = if d { fs::read_dir(e.path()).map(|r| r.count() as u64).unwrap_or(0) } else { m.map_or(0, |m| m.len()) };
        (d, n, s, mtime(&e))
    }).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| rf_core::sort::natural_cmp(&a.1, &b.1)));
    Ok(json!(v.iter().map(|(d, n, s, t)| json!({"d": d, "n": n, "s": s, "t": t})).collect::<Vec<_>>()).to_string())
}

fn mtime(e: &fs::DirEntry) -> u64 {
    e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}

fn walk(dir: &Path, root: &Path, depth: u8, out: &mut Vec<(u64, String, u64)>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.starts_with('.') || n == "Android" { continue; }
        let Ok(t) = e.file_type() else { continue };
        if t.is_dir() { if depth > 0 { walk(&e.path(), root, depth - 1, out); } }
        else if let Ok(r) = e.path().strip_prefix(root) {
            out.push((mtime(&e), r.to_string_lossy().into_owned(), e.metadata().map_or(0, |m| m.len())));
        }
    }
}

fn recent(root: &str, kind: &str) -> String {
    let exts = match kind {
        "music" => "mp3 m4a aac ogg wav flac opus",
        "pictures" => "jpg jpeg png gif webp bmp heic",
        "videos" => "mp4 mkv webm 3gp mov avi",
        "documents" => "pdf doc docx xls xlsx ppt pptx txt md csv odt ods odp rtf epub",
        _ => "",
    };
    let (_, v) = home::recent_files(Path::new(root));
    let found = v.iter().filter(|f| {
        let e = Path::new(&f.1).extension().unwrap_or_default().to_string_lossy().to_lowercase();
        (exts.is_empty() || exts.split(' ').any(|x| x == e)) && Path::new(root).join(&f.1).exists()
    });
    let limit = if exts.is_empty() { 50 } else { usize::MAX };
    json!(found.take(limit).map(|(t, n, s)| json!({"d": false, "n": n, "s": s, "t": t})).collect::<Vec<_>>()).to_string()
}

fn copy(a: &Path, b: &Path) -> io::Result<()> {
    if b.exists() || b.starts_with(a) { return Err(io::Error::other("Destination exists or is inside the source")); }
    if a.is_dir() {
        fs::create_dir(b)?;
        for e in fs::read_dir(a)? { let e = e?; copy(&e.path(), &b.join(e.file_name()))?; }
    } else { fs::copy(a, b)?; }
    Ok(())
}

fn add(z: &mut zip::ZipWriter<fs::File>, p: &Path, name: String) -> io::Result<()> {
    let o = zip::write::SimpleFileOptions::default().large_file(true);
    let m = fs::symlink_metadata(p)?;
    if m.is_dir() {
        z.add_directory(name.as_str(), o)?;
        for e in fs::read_dir(p)? { let e = e?; add(z, &e.path(), format!("{name}/{}", e.file_name().to_string_lossy()))?; }
    } else if m.is_file() {
        z.start_file(name, o)?;
        io::copy(&mut fs::File::open(p)?, z)?;
    }
    Ok(())
}

fn compress(sources: &str, dest: &str) -> io::Result<()> {
    let mut z = zip::ZipWriter::new(fs::File::create_new(dest)?);
    for s in sources.lines() {
        let p = Path::new(s);
        if Path::new(dest).starts_with(p) { return Err(io::Error::other("Zip cannot be inside its own source")); }
        add(&mut z, p, p.file_name().unwrap_or_default().to_string_lossy().into_owned())?;
    }
    z.finish()?;
    Ok(())
}

fn hash(p: &str) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    io::copy(&mut fs::File::open(p)?, &mut h)?;
    Ok(json!({"text": h.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>()}).to_string())
}

fn op(k: &str, a: &str, b: &str) -> io::Result<String> {
    let (p, q) = (Path::new(a), Path::new(b));
    match k {
        "list" => return list(a),
        "recent" => return Ok(recent(a, "")),
        "category" => return Ok(recent(a, b)),
        "mkdir" => fs::create_dir(p)?,
        "hash" => return hash(a),
        "read" => {
            if fs::metadata(p)?.len() > 1_000_000 { return Err(io::Error::other("File is over 1 MB")); }
            return Ok(json!({"text": fs::read_to_string(p)?}).to_string());
        }
        "write" => { let t = format!("{a}.tmp~"); fs::write(&t, b)?; fs::rename(&t, p)? }
        "zipdel" => edit::zip_delete(a, b)?,
        "zipadd" => edit::zip_add(a, b)?,
        "office" => return edit::office_read(a),
        "officesave" => edit::office_write(a, b)?,
        "pdfrotate" | "pdfdelete" => edit::pdf_edit(a, b.parse().unwrap_or(0), k == "pdfdelete")?,
        "download" => edit::download(a, b)?,
        "share" => return edit::share(a, b),
        "stopshare" => edit::stop(),
        "ziplist" => {
            let z = zip::ZipArchive::new(fs::File::open(p)?)?;
            return Ok(json!(z.file_names().collect::<Vec<_>>()).to_string());
        }
        "home" => return Ok(json!({"html": home::render(p, b)}).to_string()),
        "zip" => compress(a, b)?,
        "unzip" => {
            let mut z = zip::ZipArchive::new(fs::File::open(p)?)?;
            fs::create_dir(q)?;
            z.extract(q)?;
        }
        "copy" => copy(p, q)?,
        "move" => { if q.exists() { return Err(io::Error::other("Name already exists")); } fs::rename(p, q)? }
        "delete" => if p.is_dir() { fs::remove_dir_all(p)? } else { fs::remove_file(p)? },
        _ => return Err(io::Error::other("Unknown action")),
    }
    Ok("[]".into())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_rf_MainActivity_nativeOp(mut env: JNIEnv, _: JClass, k: JString, a: JString, b: JString) -> jstring {
    let mut get = |s: &JString| env.get_string(s).map(String::from).unwrap_or_default();
    let (k, a, b) = (get(&k), get(&a), get(&b));
    let out = op(&k, &a, &b).unwrap_or_else(|e| json!({"error": e.to_string()}).to_string());
    env.new_string(out).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}
