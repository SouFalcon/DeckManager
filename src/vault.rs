//! DMV1 | salt (32) | fresh XChaCha nonce (24) | authenticated JSON + tag.
use super::{R, V, json, linked, preference_file, s};
use aead::{
    Aead, KeyInit, Payload,
    rand_core::{OsRng, RngCore},
};
use chacha20poly1305::XChaCha20Poly1305;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use zeroize::{Zeroize, Zeroizing};
const MAGIC: &[u8] = b"DMV1";
const BAD: &str = "Senha mestra incorreta ou cofre danificado.";
const LOCKED: &str = "Cofre bloqueado.";
const TTL: Duration = Duration::from_secs(120);
struct Session {
    key: Zeroizing<[u8; 32]>,
    salt: [u8; 32],
    last: Instant,
}
static KEY: Mutex<Option<Session>> = Mutex::new(None);
static GENERATION: AtomicU64 = AtomicU64::new(0);
pub fn lock() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut k) = KEY.try_lock() {
        *k = None
    }
}
fn derive(pass: &str, salt: [u8; 32]) -> R<Session> {
    let mut key = Zeroizing::new([0; 32]);
    scrypt::scrypt(
        pass.as_bytes(),
        &salt,
        &scrypt::Params::new(17, 8, 1, 32)?,
        &mut *key,
    )?;
    Ok(Session {
        key,
        salt,
        last: Instant::now(),
    })
}
struct Entries(Vec<[String; 3]>);
impl Drop for Entries {
    fn drop(&mut self) {
        for item in &mut self.0 {
            item.zeroize()
        }
    }
}
fn read(path: &Path, key: &Session) -> R<Entries> {
    if fs::metadata(path)?.len() > 8 * 1024 * 1024 {
        return Err(BAD.into());
    }
    let buf = fs::read(path)?;
    if buf.len() < 76 || &buf[..4] != MAGIC || buf[4..36] != key.salt {
        return Err(BAD.into());
    }
    let cipher = XChaCha20Poly1305::new((&*key.key).into());
    let raw = Zeroizing::new(
        cipher
            .decrypt(
                (&buf[36..60]).into(),
                Payload {
                    msg: &buf[60..],
                    aad: &buf[..36],
                },
            )
            .map_err(|_| BAD)?,
    );
    Ok(Entries(serde_json::from_slice(&raw).map_err(|_| BAD)?))
}
fn write(path: &Path, key: &Session, entries: &Entries) -> R<()> {
    let raw = Zeroizing::new(serde_json::to_vec(&entries.0)?);
    if raw.len() > 8 * 1024 * 1024 - 76 {
        return Err("Cofre cheio.".into());
    }
    let mut nonce = [0u8; 24];
    OsRng.try_fill_bytes(&mut nonce).map_err(|_| "RNG")?;
    let mut header = MAGIC.to_vec();
    header.extend(key.salt);
    let cipher = XChaCha20Poly1305::new((&*key.key).into());
    let encrypted = cipher
        .encrypt(
            (&nonce).into(),
            Payload {
                msg: &raw,
                aad: &header,
            },
        )
        .map_err(|_| BAD)?;
    let tmp = super::stage(path.parent().ok_or(BAD)?)?;
    let file = tmp.0.join("vault.tmp");
    let mut out = fs::File::create_new(&file)?;
    out.write_all(&header)?;
    out.write_all(&nonce)?;
    out.write_all(&encrypted)?;
    out.sync_all()?;
    drop(out);
    fs::rename(file, path)?;
    Ok(())
}
// Optional recovery envelope. The public hint and encrypted key are bound to this vault's salt.
fn envelope(path: &Path, salt: &[u8; 32]) -> std::path::PathBuf {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    path.with_extension(format!("{}.recovery", URL_SAFE_NO_PAD.encode(salt)))
}
fn salt_of(path: &Path) -> R<[u8; 32]> {
    use std::io::Read;
    let mut h = [0; 36];
    fs::File::open(path)?.read_exact(&mut h)?;
    if &h[..4] != MAGIC {
        return Err(BAD.into());
    }
    Ok(h[4..].try_into()?)
}
fn metadata(path: &Path, salt: &[u8; 32]) -> R<V> {
    let file = envelope(path, salt);
    if linked(&file) || fs::metadata(&file)?.len() > 4096 {
        return Err(BAD.into());
    }
    Ok(serde_json::from_slice(&fs::read(file)?)?)
}
fn issue(path: &Path, key: &Session, hint: &str) -> R<String> {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    let hint = hint.trim();
    if hint.len() > 480 {
        return Err("Confira os campos.".into());
    }
    let mut code = Zeroizing::new([0u8; 32]);
    let mut nonce = [0u8; 24];
    OsRng.try_fill_bytes(&mut *code).map_err(|_| "RNG")?;
    OsRng.try_fill_bytes(&mut nonce).map_err(|_| "RNG")?;
    let aad = [key.salt.as_slice(), hint.as_bytes()].concat();
    let wrap = XChaCha20Poly1305::new((&*code).into())
        .encrypt(
            (&nonce).into(),
            Payload {
                msg: &*key.key,
                aad: &aad,
            },
        )
        .map_err(|_| BAD)?;
    let tmp = super::stage(path.parent().ok_or(BAD)?)?;
    let staged = tmp.0.join("recovery.tmp");
    let mut out = fs::File::create_new(&staged)?;
    out.write_all(&serde_json::to_vec(
        &json!({"hint":hint,"nonce":nonce,"wrapped":wrap}),
    )?)?;
    out.sync_all()?;
    drop(out);
    fs::rename(staged, envelope(path, &key.salt))?;
    Ok(URL_SAFE_NO_PAD.encode(&*code))
}
fn recover(path: &Path, code: &str) -> R<Session> {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    let salt = salt_of(path)?;
    let data = metadata(path, &salt)?;
    let code = Zeroizing::new(URL_SAFE_NO_PAD.decode(code.trim())?);
    let nonce: [u8; 24] = serde_json::from_value(data["nonce"].clone())?;
    let wrapped: Vec<u8> = serde_json::from_value(data["wrapped"].clone())?;
    let aad = [salt.as_slice(), s(&data, "hint").as_bytes()].concat();
    let raw = Zeroizing::new(
        XChaCha20Poly1305::new_from_slice(&code)
            .map_err(|_| BAD)?
            .decrypt(
                (&nonce).into(),
                Payload {
                    msg: &wrapped,
                    aad: &aad,
                },
            )
            .map_err(|_| BAD)?,
    );
    Ok(Session {
        key: Zeroizing::new(raw.as_slice().try_into()?),
        salt,
        last: Instant::now(),
    })
}
fn apply(path: &Path, session: &mut Option<Session>, v: &V) -> R<V> {
    let op = s(v, "op");
    if session.as_ref().is_some_and(|k| k.last.elapsed() >= TTL) {
        *session = None
    }
    if op == "status" {
        *session = None;
        let exists = path.try_exists()?;
        let meta = if exists && !linked(path) {
            salt_of(path).and_then(|salt| metadata(path, &salt)).ok()
        } else {
            None
        };
        return Ok(
            json!({"exists":exists,"recoverable":meta.is_some(),"hint":meta.as_ref().map(|m|s(m,"hint")).unwrap_or_default()}),
        );
    }
    let guard = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path.with_extension("lock"))?;
    guard.try_lock().map_err(|_| "Tente novamente.")?;
    let exists = path.try_exists()?;
    if exists && linked(path) {
        return Err(BAD.into());
    }
    let mut issued = None;
    if matches!(op, "unlock" | "create" | "reset") {
        *session = None;
        let pass = s(v, "master");
        if pass.len() > 1024 || pass.is_empty() {
            return Err(BAD.into());
        }
        if op == "unlock" {
            let key = derive(pass, salt_of(path)?)?;
            read(path, &key)?;
            *session = Some(key);
        } else {
            if op == "create" && exists {
                return Err("O cofre já existe.".into());
            }
            if pass.trim().chars().count() < 12 {
                return Err("Use pelo menos 12 caracteres.".into());
            }
            let hint = s(v, "hint");
            if hint.to_lowercase().contains(&pass.trim().to_lowercase()) {
                return Err("Não inclua a senha na dica.".into());
            }
            let mut previous = None;
            let entries = if op == "reset" {
                let old =
                    recover(path, s(v, "code")).map_err(|_| "Código de recuperação inválido.")?;
                previous = Some(envelope(path, &old.salt));
                read(path, &old)?
            } else {
                Entries(vec![])
            };
            let mut salt = [0u8; 32];
            OsRng.try_fill_bytes(&mut salt).map_err(|_| "RNG")?;
            let key = derive(pass, salt)?;
            issued = Some(issue(path, &key, hint)?);
            write(path, &key, &entries)?;
            if let Some(old) = previous {
                let _ = fs::remove_file(old);
            }
            *session = Some(key);
        }
    }
    let key = session.as_mut().ok_or(LOCKED)?;
    let mut entries = read(path, key)?;
    let index = v["index"].as_u64().unwrap_or(u64::MAX) as usize;
    let revision = fs::read(path)?.get(36..60).ok_or(BAD)?.to_vec();
    if !matches!(op, "create" | "unlock" | "reset") && v["revision"] != json!(revision) {
        return Err(LOCKED.into());
    }
    key.last = Instant::now();
    match op {
        "save" => {
            let name = s(v, "name").trim();
            let login = s(v, "login").trim();
            let secret = s(v, "secret");
            if name.is_empty()
                || secret.is_empty()
                || name.len() > 512
                || login.len() > 1024
                || secret.len() > 8192
            {
                return Err("Confira os campos.".into());
            }
            let row = [name.to_owned(), login.to_owned(), secret.to_owned()];
            if v["index"].is_null() {
                entries.0.push(row)
            } else {
                let old = entries.0.get_mut(index).ok_or(BAD)?;
                old.zeroize();
                *old = row
            }
            write(path, key, &entries)?;
        }
        "delete" => {
            if index >= entries.0.len() {
                return Err(BAD.into());
            }
            entries.0.remove(index).zeroize();
            write(path, key, &entries)?
        }
        "reveal" => return Ok(json!({"secret":entries.0.get(index).ok_or(BAD)?[2],"index":index})),
        "unlock" | "create" | "reset" => {}
        "issue" => {
            let pass = s(v, "master");
            let check = derive(pass, key.salt)?;
            read(path, &check)?;
            let hint = s(v, "hint");
            if hint.to_lowercase().contains(&pass.trim().to_lowercase()) {
                return Err("Não inclua a senha na dica.".into());
            }
            issued = Some(issue(path, key, hint)?);
        }
        _ => return Err(BAD.into()),
    }
    Ok(
        json!({"recovery":issued,"revision":fs::read(path)?.get(36..60).ok_or(BAD)?,"rows":entries.0.iter().map(|x|[&x[0],&x[1]]).collect::<Vec<_>>()}),
    )
}
pub fn dispatch(v: V, p: super::Proxy) {
    let epoch = GENERATION.load(Ordering::SeqCst);
    std::thread::spawn(move || handle(v, p, epoch));
}
fn handle(mut v: V, p: super::Proxy, epoch: u64) {
    let result = (|| -> R<V> {
        let mut key = KEY.lock().map_err(|_| LOCKED)?;
        if epoch != GENERATION.load(Ordering::SeqCst) {
            return Err(LOCKED.into());
        }
        let response = apply(
            &preference_file()?.with_file_name("vault.dmv"),
            &mut key,
            &v,
        );
        if epoch != GENERATION.load(Ordering::SeqCst) {
            *key = None;
            return Err(LOCKED.into());
        }
        if response.is_ok() && matches!(s(&v, "op"), "unlock" | "create" | "reset") {
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_secs(2));
                    if GENERATION.load(Ordering::SeqCst) != epoch {
                        break;
                    }
                    let Ok(mut k) = KEY.lock() else { break };
                    if k.is_none() {
                        break;
                    }
                    if k.as_ref().unwrap().last.elapsed() >= TTL {
                        *k = None;
                        break;
                    }
                }
            });
        }
        response
    })();
    for field in ["master", "secret", "code"] {
        if let V::String(x) = &mut v[field] {
            x.zeroize()
        }
    }
    if epoch == GENERATION.load(Ordering::SeqCst) {
        super::send(
            &p,
            json!({"vault":result.unwrap_or_else(|e|json!({"error":e.to_string()})),"nonce":v["nonce"]}),
        );
    }
}
#[test]
fn vault_roundtrip() -> R<()> {
    let tmp = super::stage(&std::env::temp_dir())?;
    let file = tmp.0.join("vault.dmv");
    let mut state = None;
    let login = json!({"op":"unlock","master":"example#master42"});
    let mut r = apply(
        &file,
        &mut state,
        &json!({"op":"create","master":"example#master42"}),
    )?;
    let secret = "senha-teste-+!";
    let original = r["revision"].clone();
    r = apply(
        &file,
        &mut state,
        &json!({"op":"save","name":"meu-serviço","secret":secret,"revision":original}),
    )?;
    let mut raw = fs::read(&file)?;
    for value in [secret, "meu-serviço", "example#master42"] {
        assert!(!raw.windows(value.len()).any(|x| x == value.as_bytes()))
    }
    assert_ne!(original, r["revision"]);
    assert!(apply(&file, &mut state, &json!({"op":"unlock","master":"errada"})).is_err());
    assert!(state.is_none());
    r = apply(&file, &mut state, &login)?;
    assert_eq!(
        apply(
            &file,
            &mut state,
            &json!({"op":"reveal","index":0,"revision":r["revision"]})
        )?["secret"],
        secret
    );
    assert!(
        apply(
            &file,
            &mut state,
            &json!({"op":"delete","index":0,"revision":original})
        )
        .is_err()
    );
    state.as_mut().unwrap().last -= TTL;
    assert!(
        apply(
            &file,
            &mut state,
            &json!({"op":"reveal","index":0,"revision":r["revision"]})
        )
        .is_err()
    );
    let r = apply(&file, &mut state, &login)?;
    let r = apply(
        &file,
        &mut state,
        &json!({"op":"save","name":"edit","login":"test","secret":"new","index":0,"revision":r["revision"]}),
    )?;
    assert_eq!(r["rows"][0][0], "edit");
    let r = apply(
        &file,
        &mut state,
        &json!({"op":"delete","index":0,"revision":r["revision"]}),
    )?;
    assert_eq!(r["rows"], json!([]));
    raw[60] ^= 1;
    fs::write(&file, raw)?;
    assert!(apply(&file, &mut state, &login).is_err());
    Ok(())
}

#[test]
fn reset_with_code() -> R<()> {
    let tmp = super::stage(&std::env::temp_dir())?;
    let file = tmp.0.join("vault.dmv");
    let mut state = None;
    let original = apply(
        &file,
        &mut state,
        &json!({"op":"create","master":"first example pass","hint":"summer"}),
    )?;
    let code = &original["recovery"];
    let saved = apply(
        &file,
        &mut state,
        &json!({"op":"save","name":"example","secret":"keep this","revision":original["revision"]}),
    )?;
    let metadata = apply(&file, &mut state, &json!({"op":"status"}))?;
    assert_eq!(metadata["hint"], "summer");
    let reset =
        |c: &V| json!({"op":"reset","code":c,"master":"second example pass","hint":"winter"});
    assert!(apply(&file, &mut state, &reset(&json!("wrong"))).is_err());
    let next = apply(&file, &mut state, &reset(code))?;
    assert_ne!(saved["revision"], next["revision"]);
    assert_ne!(next["recovery"], *code);
    assert_eq!(
        apply(
            &file,
            &mut state,
            &json!({"op":"reveal","index":0,"revision":next["revision"]})
        )?["secret"],
        "keep this"
    );
    assert!(apply(&file, &mut state, &reset(code)).is_err());
    assert!(
        apply(
            &file,
            &mut state,
            &json!({"op":"unlock","master":"first example pass"})
        )
        .is_err()
    );
    let opened = apply(
        &file,
        &mut state,
        &json!({"op":"unlock","master":"second example pass"}),
    )?;
    let fresh = apply(
        &file,
        &mut state,
        &json!({"op":"issue","master":"second example pass","revision":opened["revision"],"hint":"spring"}),
    )?;
    assert!(apply(&file, &mut state, &reset(&next["recovery"])).is_err());
    assert!(apply(&file, &mut state, &reset(&fresh["recovery"])).is_ok());
    Ok(())
}
