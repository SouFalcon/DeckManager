//! DeckManager envelope v1: magic, suite, 32-byte salt, STREAM nonce,
//! then 1 MiB records with 16-byte tags. Always finish with a short record.
use super::{Proxy, R, guard, json, send};
use aead::{
    KeyInit, Payload,
    rand_core::{OsRng, RngCore},
    stream::{DecryptorBE32, EncryptorBE32},
};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};
use zeroize::Zeroizing;

pub fn transform(
    src: &Path,
    target: &Path,
    password: &str,
    decode: bool,
    method: &str,
    ui: Option<&Proxy>,
) -> R<()> {
    let mut input = File::open(src)?;
    let size = input.metadata()?.len();
    let mut out = File::create_new(target)?;
    let aes = method == "dmaes";
    let mut header = vec![0u8; 5 + 32 + if aes { 7 } else { 19 }];
    let magic = if aes { b"DM01A" } else { b"DM01X" };
    if decode {
        input.read_exact(&mut header)?;
        if &header[..5] != magic {
            return Err("Formato inválido".into());
        }
    } else {
        header[..5].copy_from_slice(magic);
        OsRng
            .try_fill_bytes(&mut header[5..])
            .map_err(|_| "Falha ao gerar dados aleatórios.")?;
        out.write_all(&header)?;
    }
    let mut key = Zeroizing::new([0u8; 32]);
    let params = scrypt::Params::new(17, 8, 1, 32)?;
    scrypt::scrypt(password.as_bytes(), &header[5..37], &params, &mut *key)?;
    guard()?;
    const BLOCK: usize = 1024 * 1024;
    let mut buffer = Zeroizing::new(vec![0u8; BLOCK + if decode { 16 } else { 0 }]);
    let mut done = header.len() as u64;
    macro_rules! run {
        ($cipher:ty,$stream:ident,$next:ident,$last:ident) => {{
            let cipher=<$cipher>::new((&*key).into());
            let mut stream=$stream::from_aead(cipher,header[37..].into());
            loop {
                guard()?;
                let mut n=0;
                while n<buffer.len(){
                    let take=input.read(&mut buffer[n..])?;
                    if take==0{break}
                    n+=take;
                }
                let payload=Payload{msg:&buffer[..n],aad:&header};
                let error="Senha incorreta ou arquivo alterado.";
                if n<buffer.len(){
                    let last=Zeroizing::new(stream.$last(payload).map_err(|_|error)?);
                    out.write_all(&last)?;
                    break
                }
                let chunk=Zeroizing::new(stream.$next(payload).map_err(|_|error)?);
                out.write_all(&chunk)?;
                let prev=done;
                done+=n as u64;
                let pct=|x:u64| (x.saturating_mul(100)/size.max(1)).min(99);
                if pct(done)!=pct(prev){
                    if let Some(p)=ui{send(p,json!({"percent":pct(done)}))}
                }
            }
        }};
    }
    use aes_gcm::Aes256Gcm;
    use chacha20poly1305::XChaCha20Poly1305;
    match (aes, decode) {
        (true, true) => run!(Aes256Gcm, DecryptorBE32, decrypt_next, decrypt_last),
        (true, false) => run!(Aes256Gcm, EncryptorBE32, encrypt_next, encrypt_last),
        (false, true) => run!(XChaCha20Poly1305, DecryptorBE32, decrypt_next, decrypt_last),
        (false, false) => run!(XChaCha20Poly1305, EncryptorBE32, encrypt_next, encrypt_last),
    }
    out.sync_all()?;
    Ok(())
}
