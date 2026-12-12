// SPDX-License-Identifier: MIT
use super::*;
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use p256::ecdsa::{
    signature::{Signer, Verifier},
    Signature, SigningKey, VerifyingKey,
};

fn coordinate(value: &Value, name: &str) -> io::Result<[u8; 32]> {
    value[name]
        .as_str()
        .and_then(|s| URL_SAFE_NO_PAD.decode(s).ok())
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| invalid("release JWK has an invalid P-256 coordinate"))
}
fn public(value: &Value) -> io::Result<VerifyingKey> {
    if value["kty"] != "EC" || value["crv"] != "P-256" {
        return Err(invalid("release JWK must be EC P-256"));
    }
    let mut bytes = [0; 65];
    bytes[0] = 4;
    bytes[1..33].copy_from_slice(&coordinate(value, "x")?);
    bytes[33..].copy_from_slice(&coordinate(value, "y")?);
    VerifyingKey::from_sec1_bytes(&bytes)
        .map_err(|_| invalid("release JWK is not a P-256 curve point"))
}
/// Sign exactly these UTF8 bytes, including whitespace and property ordering.
/// The explicit key file's public half must match its private scalar.
pub fn sign_payload(payload: &str, key_path: &Path) -> io::Result<String> {
    signing_limits(payload)?;
    let key = parse(&read(key_path, 64 * 1024)?)?;
    sign_payload_admitted(payload, &key)
}

/// Sign from an already-read key snapshot; callers can bind admission and use
/// to the same bytes instead of reopening a mutable filesystem pathname.
pub fn sign_payload_key_json(payload: &str, key: &Value) -> io::Result<String> {
    signing_limits(payload)?;
    sign_payload_admitted(payload, key)
}

fn signing_limits(payload: &str) -> io::Result<()> {
    if payload.len() as u64 > JSON_LIMIT {
        return Err(invalid("signed payload exceeds its byte budget"));
    }
    // Escaping the payload into its envelope can multiply its byte length.
    const OVERHEAD: usize = "{\n  \"payload\": ,\n  \"sig\": \"\"\n}\n".len() + 88;
    if quoted_size(payload)?.saturating_add(OVERHEAD) as u64 > JSON_LIMIT {
        return Err(invalid("signed envelope exceeds its byte budget"));
    }
    Ok(())
}

fn sign_payload_admitted(payload: &str, key: &Value) -> io::Result<String> {
    let public = public(&key["public"])?;
    let private_public = public_key_half(&key["private"])?;
    if private_public != public {
        return Err(invalid("release key public and private halves disagree"));
    }
    let secret = coordinate(&key["private"], "d")?;
    let signing = SigningKey::from_slice(&secret)
        .map_err(|_| invalid("release key has an invalid private scalar"))?;
    if signing.verifying_key() != &public {
        return Err(invalid("release key scalar does not match its public half"));
    }
    let sig: Signature = signing.sign(payload.as_bytes());
    public
        .verify(payload.as_bytes(), &sig)
        .map_err(|_| invalid("release signature self-verification failed"))?;
    let envelope = json!({"payload":payload,"sig":STANDARD.encode(sig.to_bytes())});
    Ok(serde_json::to_string_pretty(&envelope)
        .map_err(|_| invalid("cannot serialize signed envelope"))?
        + "\n")
}
fn public_key_half(value: &Value) -> io::Result<VerifyingKey> {
    public(value)
}
/// Verify before parsing the payload. JSON reserialization is never signed or
/// verified in place of the exact payload string present in the envelope.
pub fn verify_envelope(raw: &str, public_jwk: &Value) -> io::Result<Value> {
    let envelope = parse(raw.as_bytes())?;
    let payload = envelope["payload"]
        .as_str()
        .ok_or_else(|| invalid("release envelope has no payload string"))?;
    let sig = envelope["sig"]
        .as_str()
        .and_then(|s| STANDARD.decode(s).ok())
        .and_then(|bytes| Signature::from_slice(&bytes).ok())
        .ok_or_else(|| invalid("release signature is not base64 P1363 r||s"))?;
    public(public_jwk)?
        .verify(payload.as_bytes(), &sig)
        .map_err(|_| invalid("release signature is INVALID"))?;
    parse(payload.as_bytes())
}
/// Read only the PUBLIC trust anchor embedded in the shipped updater.
pub fn release_public_key(root: &Path) -> io::Result<Value> {
    let source = String::from_utf8(read(&root.join("kernel/src/update.ts"), JSON_LIMIT)?)
        .map_err(|_| invalid("updater source is not UTF8"))?;
    let block = regex::Regex::new(r"const PUBLIC_KEY_JWK = \{([\s\S]*?)\} as const")
        .unwrap()
        .captures(&source)
        .ok_or_else(|| invalid("updater has no PUBLIC_KEY_JWK"))?;
    let mut key = json!({});
    for property in regex::Regex::new(r"(\w+):\s*'([^']*)'")
        .unwrap()
        .captures_iter(&block[1])
    {
        key[&property[1]] = json!(&property[2]);
    }
    public(&key)?;
    Ok(key)
}
