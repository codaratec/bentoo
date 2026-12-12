// SPDX-License-Identifier: AGPL-3.0-only
// Original key/signStatement contract: lever.mjs + kernel/src/statements.ts.
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use p256::{
    ecdsa::{signature::Signer, Signature, SigningKey},
    elliptic_curve::{
        rand_core::{OsRng, RngCore},
        sec1::ToEncodedPoint,
        zeroize::Zeroizing,
    },
    SecretKey,
};
use serde_json::{json, Value};
pub(super) fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut b = [0; N];
    OsRng
        .try_fill_bytes(&mut b)
        .map_err(|_| invalid("operating-system entropy unavailable"))?;
    Ok(b)
}
fn fresh() -> io::Result<SecretKey> {
    for _ in 0..128 {
        if let Ok(k) = SecretKey::from_slice(&Zeroizing::new(random::<32>()?)[..]) {
            return Ok(k);
        }
    }
    Err(invalid("P-256 entropy rejection bound"))
}
fn b64(bytes: impl AsRef<[u8]>) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}
pub(super) fn jwk(key: &SecretKey) -> Value {
    let p = key.public_key().to_encoded_point(false);
    json!({"key_ops":["sign"],"ext":true,"kty":"EC","x":b64(p.x().unwrap()),"y":b64(p.y().unwrap()),"crv":"P-256","d":b64(key.to_bytes())})
}
pub(super) fn keygen(path: &Path, inputs: &InputSnapshot) -> io::Result<Outcome> {
    let key = fresh()?;
    let bytes = Zeroizing::new(serde_json::to_vec(&jwk(&key)).map_err(invalid)?);
    inputs.verify()?;
    let mut file = match crate::private_file::NewPrivateFile::create(path) {
        Ok(v) => v,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            return Ok(Outcome::usage(format!(
                "keygen refuses to overwrite {}; choose a fresh path",
                path.display()
            )))
        }
        Err(e) => return Err(e),
    };
    if let Err(error) = file
        .write_all(&bytes)
        .and_then(|_| inputs.verify())
        .and_then(|_| file.finish())
    {
        return Err(match file.rollback(){Ok(())=>error,Err(cleanup)=>invalid(format!("keygen failed ({error}); rollback failed at {} ({cleanup}); retain and inspect this path",path.display()))});
    }
    drop(file);
    Ok(Outcome {
        code: 0,
        logs: vec![format!(
            "wrote {}; LEVER_PUBKEY = {}",
            path.display(),
            b64(key.public_key().to_encoded_point(false).as_bytes())
        )],
        totals: None,
    })
}
pub(super) fn read(path: &Path, inputs: &mut InputSnapshot) -> io::Result<SigningKey> {
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let bytes = Zeroizing::new(inputs.read(&path, 16 * 1024)?);
    let j: Value = serde_json::from_slice(&bytes)
        .map_err(|_| invalid("lever key is not admitted JSON JWK"))?;
    let decode = |name: &str| -> io::Result<Vec<u8>> {
        let s = j[name]
            .as_str()
            .ok_or_else(|| invalid("lever key needs canonical P-256 private members"))?;
        let bytes = URL_SAFE_NO_PAD
            .decode(s)
            .map_err(|_| invalid("lever key needs canonical base64url"))?;
        if b64(&bytes) != s || bytes.len() != 32 {
            return Err(invalid("lever key private/point member shape"));
        }
        Ok(bytes)
    };
    if j["kty"] != "EC"
        || j["crv"] != "P-256"
        || j.get("key_ops").is_some_and(|v| v != &json!(["sign"]))
        || j.get("use").is_some_and(|v| v != "sig")
        || j.get("alg").is_some_and(|v| v != "ES256")
        || j.get("ext").is_some_and(|v| !v.is_boolean())
    {
        return Err(invalid("lever key must be a signing P-256 private JWK"));
    }
    let d = Zeroizing::new(decode("d")?);
    let key = SigningKey::from_slice(&d).map_err(|_| invalid("lever key scalar is not P-256"))?;
    let p = key.verifying_key().to_encoded_point(false);
    if decode("x")? != p.x().unwrap().as_slice() || decode("y")? != p.y().unwrap().as_slice() {
        return Err(invalid("lever private/public JWK members disagree"));
    }
    inputs.verify()?;
    Ok(key)
}
pub(super) fn sign(key: &SigningKey, command: &str) -> String {
    let sig: Signature = key.sign(command.as_bytes());
    let low = sig.normalize_s().unwrap_or(sig);
    b64(low.to_bytes())
}
pub(super) fn nonce() -> io::Result<String> {
    Ok(b64(random::<18>()?))
}
