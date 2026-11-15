//! Offline license verification for the Pro edition.
//!
//! Keys are `CAIRN1.<b64url(payload)>.<b64url(ed25519 sig)>`; the payload is
//! signed JSON minted by `scripts/mint-license.mjs` after a Stripe purchase.
//! The binary embeds only the public key — valid keys cannot be forged
//! without the private key (kept outside the repo under `.keys/`).

use std::path::Path;

use ed25519_dalek::{Signature, Verifier, VerifyingKey};

const LICENSE_FILE: &str = "cairn-license.json";

/// Embedded Ed25519 public key — matches `.keys/license-private.pem`.
const PUBKEY_B64: &str = "L7GPYltLhXxdOPtGlhKJc7oAx+gSytoa+q5iZ+/bsRg=";

#[derive(Clone, serde::Serialize)]
pub struct LicenseInfo {
    pub email: String,
    pub session: String,
    pub iat: u64,
}

#[derive(serde::Deserialize)]
struct Payload {
    v: u32,
    email: String,
    session: String,
    iat: u64,
}

#[derive(serde::Deserialize)]
struct StoredLicense {
    key: String,
}

fn b64_decode(s: &str) -> Result<Vec<u8>, String> {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    URL_SAFE_NO_PAD
        .decode(s)
        .or_else(|_| base64::engine::general_purpose::STANDARD.decode(s))
        .map_err(|_| "malformed license key".to_string())
}

fn verify_key(key: &str) -> Result<LicenseInfo, String> {
    let body = key
        .strip_prefix("CAIRN1.")
        .ok_or_else(|| "not a Cairn license key".to_string())?;
    let (payload_b64, sig_b64) = body
        .rsplit_once('.')
        .ok_or_else(|| "malformed license key".to_string())?;

    let payload_bytes = b64_decode(payload_b64)?;
    let sig_bytes = b64_decode(sig_b64)?;
    let sig = Signature::from_slice(&sig_bytes).map_err(|_| "bad signature".to_string())?;
    let pubkey = VerifyingKey::from_bytes(
        &b64_decode(PUBKEY_B64)?
            .try_into()
            .map_err(|_| "bad public key".to_string())?,
    )
    .map_err(|_| "bad public key".to_string())?;
    pubkey
        .verify(&payload_bytes, &sig)
        .map_err(|_| "invalid license key".to_string())?;

    let p: Payload = serde_json::from_slice(&payload_bytes)
        .map_err(|_| "malformed license payload".to_string())?;
    if p.v != 1 || p.email.is_empty() || p.session.is_empty() {
        return Err("unsupported license payload".into());
    }
    Ok(LicenseInfo {
        email: p.email,
        session: p.session,
        iat: p.iat,
    })
}

/// Verifies the stored key at startup — a tampered license file just means
/// Pro stays locked.
pub fn load(dir: &Path) -> Option<LicenseInfo> {
    let stored: StoredLicense =
        serde_json::from_str(&std::fs::read_to_string(dir.join(LICENSE_FILE)).ok()?).ok()?;
    verify_key(&stored.key).ok()
}

pub fn activate(dir: &Path, key: &str) -> Result<LicenseInfo, String> {
    let info = verify_key(key)?;
    let json = serde_json::to_string_pretty(&serde_json::json!({ "key": key }))
        .map_err(|e| e.to_string())?;
    std::fs::write(dir.join(LICENSE_FILE), json).map_err(|e| format!("save failed: {e}"))?;
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Fixture minted by `scripts/mint-license.mjs` with the real private key —
    // proves the Node signing path and this verifier stay compatible.
    const GOOD: &str = "CAIRN1.eyJ2IjoxLCJlbWFpbCI6InRlc3RAY2Fpcm4uZGV2Iiwic2Vzc2lvbiI6ImNzX3Rlc3RfZml4dHVyZSIsImlhdCI6MTc5NDY4MzgxOH0.4ZtCawFYsATsp2lmAgWaueaYnhArQB5oUCPJdP1_YeFLjn2F2Ev795PLtxBQBwhnCTOdK_1DsMCanWtbZLCNCg";

    #[test]
    fn accepts_valid_key() {
        let info = verify_key(GOOD).unwrap();
        assert_eq!(info.email, "test@cairn.dev");
        assert_eq!(info.session, "cs_test_fixture");
    }

    #[test]
    fn rejects_tampered_key() {
        let tampered = GOOD.replacen("eyJ2", "eyJ3", 1);
        assert!(verify_key(&tampered).is_err());
        assert!(verify_key("CAIRN1.garbage").is_err());
        assert!(verify_key("NOT-A-KEY").is_err());
    }

    #[test]
    fn rejects_forged_signature() {
        // Valid payload, wrong signature bytes — must fail verification.
        let (payload, _sig) = GOOD
            .strip_prefix("CAIRN1.")
            .unwrap()
            .rsplit_once('.')
            .unwrap();
        let key = format!("CAIRN1.{payload}.AAAA");
        assert!(verify_key(&key).is_err());
    }
}
