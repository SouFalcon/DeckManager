use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use semver::Version;
use sha2::{Digest, Sha256};
use url::Url;
use windows::Win32::Security::Cryptography::*;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const GITHUB: &str = "https://github.com/SouFalcon/DeckManager/releases/latest/download/";
pub const DEFAULT_FEED: &str = match option_env!("DECKMANAGER_FEED") {
    Some(v) => v,
    None => GITHUB,
};

fn manifest(base: &str) -> R<Url> {
    let mut url = Url::parse(base.trim())?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || url.password().is_some()
        || !url.username().is_empty()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("HTTPS".into());
    }
    if !url.path().ends_with("/latest.json") {
        url.path_segments_mut()
            .map_err(|_| "URL")?
            .pop_if_empty()
            .push("latest.json");
    }
    Ok(url)
}
fn verify(v: &V) -> R<Version> {
    let ver = Version::parse(s(v, "version"))?;
    let hash = s(v, "sha256");
    if hash.len() != 64
        || !hash.bytes().all(|c| c.is_ascii_hexdigit())
        || !ver.pre.is_empty()
        || !ver.build.is_empty()
    {
        return Err("Manifesto inválido".into());
    }
    let sig = STANDARD.decode(s(v, "signature"))?;
    verify_signature(&format!("DeckManager/windows-x64/{ver}/{hash}"), &sig)?;
    Ok(ver)
}
fn verify_signature(message: &str, sig: &[u8]) -> R<()> {
    if sig.len()!=64 {return Err("Assinatura inválida".into())}
    let digest = Sha256::digest(message.as_bytes());
    unsafe {
        let mut alg = BCRYPT_ALG_HANDLE::default();
        let mut key = BCRYPT_KEY_HANDLE::default();
        BCryptOpenAlgorithmProvider(
            &mut alg,
            BCRYPT_ECDSA_P256_ALGORITHM,
            None,
            BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0),
        )
        .ok()?;
        let import = BCryptImportKeyPair(
            alg,
            None,
            BCRYPT_ECCPUBLIC_BLOB,
            &mut key,
            include_bytes!("../release-tools/publisher.pub"),
            0,
        );
        let valid = import.is_ok()
            && BCryptVerifySignature(key, None, &digest, sig, BCRYPT_FLAGS(0)).is_ok();
        if import.is_ok() {
            let _ = BCryptDestroyKey(key);
        }
        let _ = BCryptCloseAlgorithmProvider(alg, 0);
        if !valid {
            return Err("Assinatura inválida".into());
        }
    }
    Ok(())
}
// The version and purpose bind this signature to the core, independently of the full manifest.
fn verify_core(mut bytes: Vec<u8>, ver: &Version) -> R<()> {
    let slot = modules::CORE as usize - 88;
    if bytes.len()!=modules::CORE as usize || &bytes[slot..slot+8]!=b"DMSIGN01"
        || &bytes[slot+72..slot+80]!=b"DMCORE01" {
        return Err("Núcleo incompleto ou incompatível".into());
    }
    let sig = bytes[slot+8..slot+72].to_vec();
    bytes[slot..slot+72].fill(0);
    let hash = Sha256::digest(&bytes);
    verify_signature(&format!("DeckManager/core/windows-x64/{ver}/{hash:x}"), &sig)
}
fn release_file(url: &Url, ver: &Version) -> R<Url> {
    if url.as_str() == format!("{GITHUB}latest.json") {
        // Pin the verified version even if another release becomes latest.
        return Ok(url.join(&format!("../../download/v{ver}/DeckManager-{ver}-Core.exe"))?);
    }
    Ok(url.join(&format!("DeckManager-{ver}-Setup.exe"))?)
}
fn fetch(feed: &str) -> R<(Version, String, Url)> {
    let url = manifest(feed)?;
    let mut request = url.clone();
    if url.as_str() == format!("{GITHUB}latest.json") {
        let minute = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs() / 60;
        request.query_pairs_mut().append_pair("check", &minute.to_string());
    }
    let output = updates::curl()
        .args([
            "--max-time",
            "20",
            "--max-filesize",
            "16384",
            "-H",
            "Cache-Control: no-cache",
        ])
        .arg(request.as_str())
        .stdout(Stdio::piped())
        .output()?;
    if !output.status.success() {
        return Err("HTTPS".into());
    }
    let v: V = serde_json::from_slice(&output.stdout)?;
    let ver = verify(&v)?;
    let link = release_file(&url, &ver)?;
    Ok((ver, s(&v, "sha256").to_owned(), link))
}
pub fn check(feed: String) -> V {
    if feed.trim().is_empty() {
        return json!({"status":"off"});
    }
    match fetch(&feed) {
        Ok((version, _, _)) => {
            json!({"status":"ok","version":version.to_string(),"available":version>Version::parse(VERSION).unwrap()})
        }
        Err(_) => json!({"status":"failed"}),
    }
}
fn response_size(headers:&[u8])->Option<u64>{
    let mut size=None;
    for line in String::from_utf8_lossy(headers).lines(){
        if line.starts_with("HTTP/"){size=None}
        if let Some((name,val))=line.split_once(':'){
            if name.eq_ignore_ascii_case("content-length"){size=val.trim().parse().ok()}
        }
    }
    size
}
#[test]
fn redirected_size(){
    assert_eq!(response_size(b"HTTP/1.1 302\r\nContent-Length: 21\r\nHTTP/2 200\r\ncontent-length: 321\r\n"),Some(321));
    assert_eq!(response_size(b"HTTP/1.1 302\nContent-Length: 21\nHTTP/2 200\n"),None);
}
pub fn install(v: &V,p:&Proxy) -> R<PathBuf> {
    let (ver, _, link) = fetch(s(v, "feed"))?;
    if ver <= Version::parse(VERSION)? || ver.to_string() != s(v, "version") {
        return Err("Verifique as atualizações novamente.".into());
    }
    let root = preference_file()?.parent().unwrap().join("updates");
    fs::create_dir_all(&root)?;
    let tmp = stage(&root)?;
    let file = tmp.0.join("download.part");
    guard()?;
    let headers=tmp.0.join("headers");
    let mut total=None;
    let mut prev=None;
    wait_reporting(
        updates::curl()
            .args(["--range", &format!("0-{}", modules::CORE-1),
                "--max-filesize", &modules::CORE.to_string(),
                "--max-time", "300", "--dump-header"]).arg(&headers).arg("-o")
            .arg(&file)
            .arg(link.as_str())
            .spawn()?,
        || {
            let done=fs::metadata(&file).map(|m|m.len()).unwrap_or(0);
            if prev==Some(done){return}
            prev=Some(done);
            if done>0 && total.is_none(){
                if let Ok(mut f)=fs::File::open(&headers){
                    let mut data=Vec::new();
                    if Read::take(&mut f,131072).read_to_end(&mut data).is_ok(){total=response_size(&data)}
                }
            }
            send(p,json!({"appProgress":{"phase":"download","done":done,"total":total}}));
        }
    )?;
    guard()?;
    send(p,json!({"appProgress":{"phase":"verify"}}));
    if file.metadata()?.len()!=modules::CORE {return Err("Download incompleto".into())}
    verify_core(fs::read(&file)?, &ver)?;
    guard()?;
    send(p,json!({"appProgress":{"phase":"prepare"}}));
    let exe = root.join(format!("DeckManager-{ver}-Core.exe"));
    fs::rename(file, &exe)?;
    Ok(exe)
}
pub fn validate_package(path: &Path) -> R<()> {
    let v: V = serde_json::from_slice(&fs::read(path.join("latest.json"))?)?;
    let ver = verify(&v)?;
    let mut core = Vec::new();
    fs::File::open(path.join(format!("DeckManager-{ver}-Setup.exe")))?
        .take(modules::CORE).read_to_end(&mut core)?;
    verify_core(core.clone(), &ver)?;
    if verify_core(core.clone(), &Version::new(ver.major,ver.minor,ver.patch+1)).is_ok(){
        return Err("Versão do núcleo inválida".into());
    }
    for i in [0,core.len()-80,core.len()-1] {
        core[i]^=1;
        if verify_core(core.clone(),&ver).is_ok(){return Err("Falha na validação do núcleo".into())}
        core[i]^=1;
    }
    let mut fake = v.clone();
    fake["version"] = json!("9.8.7");
    if verify(&fake).is_ok()
        || ver.to_string() != VERSION
        || tools::digest(&path.join(format!("DeckManager-{ver}-Setup.exe")))? != s(&v, "sha256")
    {
        return Err("Pacote inválido".into());
    }
    Ok(())
}
#[cfg(test)]
#[test]
#[ignore = "Requires the live release server"]
fn public_release() {
    let (version, hash, url) = fetch("https://deckmanager.erupsy.com/").unwrap();
    assert_eq!(version.to_string(), VERSION);
    assert!(version > Version::parse("1.1.0").unwrap());
    let local: V = serde_json::from_slice(&fs::read("public/latest.json").unwrap()).unwrap();
    assert_eq!(hash, s(&local, "sha256"));
    assert_eq!(url.path(), format!("/DeckManager-{version}-Setup.exe"));
}

#[cfg(test)]
#[test]
fn feeds() {
    let ver = Version::parse("1.4.18").unwrap();
    assert_eq!(release_file(&manifest(GITHUB).unwrap(), &ver).unwrap().as_str(),
        "https://github.com/SouFalcon/DeckManager/releases/download/v1.4.18/DeckManager-1.4.18-Core.exe");
    assert_eq!(release_file(&manifest("https://example.org/dm").unwrap(), &ver).unwrap().path(),
        "/dm/DeckManager-1.4.18-Setup.exe");
    assert!(manifest("http://example.org").is_err());
    assert_eq!(
        manifest("https://example.org/dm").unwrap().as_str(),
        "https://example.org/dm/latest.json"
    );
    assert!(
        verify(&json!({"version":"9.9.9","sha256":"0".repeat(64),"signature":"AAAA"})).is_err()
    );
}
