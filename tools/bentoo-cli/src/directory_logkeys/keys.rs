// SPDX-License-Identifier: AGPL-3.0-only
// Original key formats and domains: server/directory/logkeys.mjs, rosterlog.js.
use super::*;
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use p256::{
    elliptic_curve::{
        rand_core::{OsRng, RngCore},
        sec1::ToEncodedPoint,
        zeroize::Zeroizing,
    },
    SecretKey,
};
use serde_json::json;
use sha2::{Digest, Sha256};

// No Debug/Serialize implementation: private bytes go only to the owned file.
pub(super) struct Material {
    pub(super) seed: Zeroizing<[u8; 32]>,
    pub(super) vrf: SecretKey,
}
pub(super) struct Generated {
    pub(super) secrets: Zeroizing<Vec<u8>>,
    pub(super) vkey: String,
    pub(super) vrf_public: String,
}
fn random() -> io::Result<Zeroizing<[u8; 32]>> {
    let mut bytes = Zeroizing::new([0; 32]);
    OsRng
        .try_fill_bytes(bytes.as_mut())
        .map_err(|_| invalid("operating-system entropy unavailable"))?;
    Ok(bytes)
}
pub(super) fn vkey(name: &str, public: &[u8; 32]) -> String {
    let mut digest = Sha256::new();
    digest.update(name.as_bytes());
    digest.update([0x0a, 0x01]);
    digest.update(public);
    let digest = digest.finalize();
    let key_id = digest[..4]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let mut typed = [0; 33];
    typed[0] = 1;
    typed[1..].copy_from_slice(public);
    format!("{name}+{key_id}+{}", STANDARD.encode(typed))
}
impl Material {
    pub(super) fn fresh() -> io::Result<Self> {
        let seed = random()?;
        for _ in 0..128 {
            if let Ok(vrf) = SecretKey::from_slice(random()?.as_ref()) {
                return Ok(Self { seed, vrf });
            }
        }
        Err(invalid("OS entropy failed the P256 scalar rejection bound"))
    }
    pub(super) fn output(&self, name: &str) -> io::Result<Generated> {
        let log = ed25519_dalek::SigningKey::from_bytes(&self.seed);
        let public = log.verifying_key().to_bytes();
        let jwk = json!({"kty":"OKP","crv":"Ed25519","d":URL_SAFE_NO_PAD.encode(self.seed.as_ref()),"x":URL_SAFE_NO_PAD.encode(public)});
        let secret = json!({"LOG_KEY_JWK":serde_json::to_string(&jwk).map_err(invalid)?,"VRF_KEY":URL_SAFE_NO_PAD.encode(self.vrf.to_bytes())});
        let mut bytes = serde_json::to_vec_pretty(&secret).map_err(invalid)?;
        bytes.push(b'\n');
        Ok(Generated {
            secrets: Zeroizing::new(bytes),
            vkey: vkey(name, &public),
            vrf_public: URL_SAFE_NO_PAD
                .encode(self.vrf.public_key().to_encoded_point(true).as_bytes()),
        })
    }
}
