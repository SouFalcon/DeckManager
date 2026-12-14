use super::*;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, atomic::AtomicU64};

static PATHS: LazyLock<Mutex<HashMap<u64, PathBuf>>> = LazyLock::new(Default::default);
static NEXT: AtomicU64 = AtomicU64::new(1);

fn mime(p: &Path) -> Option<&'static str> {
    match p.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

// Only paths supplied by the file picker, drop handler or Upscayl can be served.
pub fn register(p: &Path) -> Option<u64> {
    mime(p)?;
    let id = NEXT.fetch_add(1, SeqCst);
    PATHS.lock().ok()?.insert(id, p.to_owned());
    Some(id)
}
pub fn forget(ids: &V) {
    if let (Some(ids), Ok(mut paths)) = (ids.as_array(), PATHS.lock()) {
        for id in ids.iter().filter_map(V::as_u64) {
            paths.remove(&id);
        }
    }
}
fn load(id: u64) -> Option<(&'static str, Vec<u8>)> {
    let p = PATHS.lock().ok()?.get(&id)?.clone();
    if linked(&p) || !p.is_file() {
        return None;
    }
    let data = fs::read(&p).ok()?;
    let kind = mime(&p)?;
    match kind {
        "image/png" if data.starts_with(b"\x89PNG\r\n\x1a\n") => {}
        "image/jpeg" if data.starts_with(&[255, 216, 255]) => {}
        "image/webp" if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") => {}
        _ => return None,
    }
    Some((kind, data))
}
pub fn serve(req: wry::http::Request<Vec<u8>>, responder: wry::RequestAsyncResponder) {
    let id = req
        .uri()
        .path()
        .strip_prefix('/')
        .and_then(|v| v.parse::<u64>().ok());
    thread::spawn(move || {
        let response = wry::http::Response::builder()
            .header("X-Content-Type-Options", "nosniff")
            .header("Cache-Control", "no-store");
        let result = match id.and_then(load) {
            Some((mime, data)) => response.header("Content-Type", mime).body(data),
            None => response.status(404).body(Vec::new()),
        };
        responder.respond(result.unwrap());
    });
}
#[test]
fn scoped_images() -> R<()> {
    let id = register(Path::new("mark.png")).unwrap();
    assert_eq!(load(id).unwrap().0, "image/png");
    assert!(register(Path::new("Cargo.toml")).is_none());
    forget(&json!([id]));
    assert!(load(id).is_none());
    Ok(())
}
