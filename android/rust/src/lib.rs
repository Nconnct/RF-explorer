use jni::{JNIEnv, objects::{JClass, JString}, sys::jstring};
use serde_json::json;
use std::{fs, io, path::Path};

fn list(dir: &str) -> io::Result<String> {
    let mut v: Vec<(bool, String, u64)> = fs::read_dir(dir)?.flatten().map(|e| {
        let m = e.metadata().ok();
        let d = m.as_ref().is_some_and(|m| m.is_dir());
        let n = e.file_name().to_string_lossy().into_owned();
        let s = if d { fs::read_dir(e.path()).map(|r| r.count() as u64).unwrap_or(0) } else { m.map_or(0, |m| m.len()) };
        (d, n, s)
    }).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| rf_core::sort::natural_cmp(&a.1, &b.1)));
    Ok(json!(v.iter().map(|(d, n, s)| json!({"d": d, "n": n, "s": s})).collect::<Vec<_>>()).to_string())
}

fn copy(a: &Path, b: &Path) -> io::Result<()> {
    if b.exists() || b.starts_with(a) { return Err(io::Error::other("Destination exists or is inside the source")); }
    if a.is_dir() {
        fs::create_dir(b)?;
        for e in fs::read_dir(a)? { let e = e?; copy(&e.path(), &b.join(e.file_name()))?; }
    } else { fs::copy(a, b)?; }
    Ok(())
}

fn op(k: &str, a: &str, b: &str) -> io::Result<String> {
    let (p, q) = (Path::new(a), Path::new(b));
    match k {
        "list" => return list(a),
        "mkdir" => fs::create_dir(p)?,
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
