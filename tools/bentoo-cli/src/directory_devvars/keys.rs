// SPDX-License-Identifier: AGPL-3.0-only
// Original directory tooling: server/directory/lever.mjs and logkeys.mjs.
// See server/directory/LICENSE.
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use p256::{
    elliptic_curve::{
        rand_core::{OsRng, RngCore},
        sec1::ToEncodedPoint,
        zeroize::Zeroizing,
    },
    SecretKey,
};
use serde_json::json;

// Never Debug/Serialize private material. These bytes are only written through
// the restrictive CREATE_NEW secret-file helper.
pub(super) struct Material {
    pub(super) directory: SecretKey,
    pub(super) drill: SecretKey,
    pub(super) challenge: Zeroizing<[u8; 32]>,
    pub(super) log_seed: Zeroizing<[u8; 32]>,
    pub(super) vrf: SecretKey,
}
pub(super) struct Files {
    pub(super) key: Zeroizing<Vec<u8>>,
    pub(super) vars: Zeroizing<Vec<u8>>,
}
fn random() -> io::Result<Zeroizing<[u8; 32]>> {
    let mut out = Zeroizing::new([0; 32]);
    OsRng
        .try_fill_bytes(out.as_mut())
        .map_err(|_| invalid("operating-system entropy unavailable"))?;
    Ok(out)
}
fn scalar() -> io::Result<SecretKey> {
    // Rejection sampling is the same scalar domain as the original VRF helper;
    // a broken entropy source cannot make this loop unbounded.
    for _ in 0..128 {
        if let Ok(key) = SecretKey::from_slice(random()?.as_ref()) {
            return Ok(key);
        }
    }
    Err(invalid(
        "operating-system entropy failed P-256 scalar sampling",
    ))
}
fn encoded(bytes: impl AsRef<[u8]>) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}
fn jwk(key: &SecretKey) -> serde_json::Value {
    let point = key.public_key().to_encoded_point(false);
    // WebCrypto export order is observable in the original two output files.
    json!({"key_ops":["sign"],"ext":true,"kty":"EC","x":encoded(point.x().unwrap()),"y":encoded(point.y().unwrap()),"crv":"P-256","d":encoded(key.to_bytes())})
}
fn raw(key: &SecretKey) -> String {
    encoded(key.public_key().to_encoded_point(false).as_bytes())
}
pub(super) fn quote(value: &str) -> String {
    if value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        value.to_owned()
    } else {
        format!("'{value}'")
    }
}
impl Material {
    pub(super) fn fresh() -> io::Result<Self> {
        Ok(Self {
            directory: scalar()?,
            drill: scalar()?,
            challenge: random()?,
            log_seed: random()?,
            vrf: scalar()?,
        })
    }
    pub(super) fn files(&self) -> io::Result<Files> {
        let log = ed25519_dalek::SigningKey::from_bytes(&self.log_seed);
        let log_jwk = json!({"kty":"OKP","crv":"Ed25519","d":encoded(self.log_seed.as_ref()),"x":encoded(log.verifying_key().as_bytes())});
        let fields = [
            ("DEV", "1".into()),
            ("MAILER", "log".into()),
            ("DIR_KID", "dev-1".into()),
            (
                "DIR_KEY_JWK",
                serde_json::to_string(&jwk(&self.directory)).map_err(invalid)?,
            ),
            (
                "DIR_PUBKEYS",
                serde_json::to_string(&json!([{"kid":"dev-1","pub":raw(&self.directory)}]))
                    .map_err(invalid)?,
            ),
            ("CHALLENGE_KEY", encoded(self.challenge.as_ref())),
            ("LEVER_PUBKEY", raw(&self.drill)),
            ("MIN_COUNTERSIGN_AT", "1767225600000".into()),
            (
                "LOG_KEY_JWK",
                serde_json::to_string(&log_jwk).map_err(invalid)?,
            ),
            ("VRF_KEY", encoded(self.vrf.to_bytes())),
        ];
        let mut vars = Zeroizing::new(Vec::new());
        for (key, value) in fields {
            vars.extend_from_slice(format!("{key}={}\n", quote(&value)).as_bytes());
        }
        Ok(Files {
            key: Zeroizing::new(serde_json::to_vec(&jwk(&self.drill)).map_err(invalid)?),
            vars,
        })
    }
}
