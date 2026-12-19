// SPDX-License-Identifier: GPL-3.0-only
//! Ed25519 manifest signature verification (Fail-Closed, ADR-0009 §2.4).

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rv_core::UPDATE_SIGNING_PUBLIC_KEY_B64;

/// Raw Ed25519 signature length in bytes.
pub const ED25519_SIGNATURE_BYTES: usize = 64;

/// Decodes a standard-Base64 raw 32-byte Ed25519 public key.
pub fn decode_public_key_b64(key_b64: &str) -> Result<[u8; 32], String> {
    let decoded = STANDARD
        .decode(key_b64.trim())
        .map_err(|_| "update signing public key is not valid base64".to_owned())?;
    decoded
        .try_into()
        .map_err(|_| "update signing public key must be exactly 32 bytes".to_owned())
}

/// Returns the compiled-in production update-signing public key.
pub fn production_public_key() -> Result<[u8; 32], String> {
    decode_public_key_b64(UPDATE_SIGNING_PUBLIC_KEY_B64)
}

/// Verifies a Base64-encoded Ed25519 signature over the exact manifest bytes.
///
/// Missing, non-Base64, wrong-length, or mismatched signatures all return `Err`.
pub fn verify_ed25519_message(
    message: &[u8],
    signature_b64: &str,
    public_key: &[u8; 32],
) -> Result<(), String> {
    let trimmed = signature_b64.trim();
    if trimmed.is_empty() {
        return Err("update manifest signature is missing".to_owned());
    }
    let signature = STANDARD
        .decode(trimmed)
        .map_err(|_| "update manifest signature is not valid base64".to_owned())?;
    if signature.len() != ED25519_SIGNATURE_BYTES {
        return Err(format!(
            "update manifest signature must be {ED25519_SIGNATURE_BYTES} bytes"
        ));
    }
    let verifier =
        ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, public_key.as_slice());
    verifier
        .verify(message, &signature)
        .map_err(|_| "update manifest signature verification failed".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::STANDARD;
    use ring::rand::SystemRandom;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    fn test_keypair() -> (Ed25519KeyPair, [u8; 32]) {
        let rng = SystemRandom::new();
        let pkcs8 = match Ed25519KeyPair::generate_pkcs8(&rng) {
            Ok(doc) => doc,
            Err(err) => panic!("generate keypair failed: {err:?}"),
        };
        let pair = match Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()) {
            Ok(pair) => pair,
            Err(err) => panic!("parse keypair failed: {err:?}"),
        };
        let public = pair.public_key().as_ref();
        let mut key = [0u8; 32];
        key.copy_from_slice(public);
        (pair, key)
    }

    #[test]
    fn production_public_key_decodes_to_32_bytes() {
        let key = production_public_key();
        assert_eq!(
            key,
            Ok([
                0x7d, 0x6a, 0x34, 0x20, 0xcb, 0x8a, 0x40, 0x26, 0x1c, 0x1a, 0x97, 0x1f, 0x1a, 0x02,
                0x11, 0x48, 0xe8, 0x82, 0x3c, 0xea, 0x9e, 0xf5, 0x76, 0xe6, 0x86, 0xc9, 0x36, 0xff,
                0x35, 0x15, 0xd1, 0x23,
            ])
        );
    }

    #[test]
    fn valid_signature_verifies_and_tampering_is_rejected() {
        let (pair, public) = test_keypair();
        let message = b"{\"schema_version\":2}";
        let signature = STANDARD.encode(pair.sign(message).as_ref());
        assert_eq!(verify_ed25519_message(message, &signature, &public), Ok(()));
        assert!(verify_ed25519_message(b"tampered", &signature, &public).is_err());
        assert!(verify_ed25519_message(message, "", &public).is_err());
        assert!(verify_ed25519_message(message, "not base64 !!", &public).is_err());
        let short = STANDARD.encode([0u8; 10]);
        assert!(verify_ed25519_message(message, &short, &public).is_err());
        let (_, other_public) = test_keypair();
        assert!(verify_ed25519_message(message, &signature, &other_public).is_err());
    }

    #[test]
    fn malformed_public_keys_are_rejected() {
        assert!(decode_public_key_b64("").is_err());
        assert!(decode_public_key_b64("AAAA").is_err());
        let too_long = STANDARD.encode([7u8; 33]);
        assert!(decode_public_key_b64(&too_long).is_err());
    }

    #[test]
    fn openssl_pkeyutl_signature_interoperates_with_ring() {
        // Vector generated with: openssl genpkey -algorithm ED25519;
        // openssl pkeyutl -sign -rawin -inkey priv.pem -in msg.bin -out sig.bin.
        let public_b64 = "NZu6EmUvulLk/5YJe/tN51xl9ZXg8S/8dAvTm7EpPtM=";
        let signature_b64 = "lnFsLDWn7PDUm2dC00pshpcVitfHMVDAyF3+Rh7cA1s4qarnk8HXI2pWxp6hmHH6YezhYf2uUo6QaZKDCzycAQ==";
        let message = b"RookieView-v0.1.2-ed25519-interop-vector";
        let key = match decode_public_key_b64(public_b64) {
            Ok(key) => key,
            Err(err) => panic!("test key decode failed: {err}"),
        };
        assert_eq!(verify_ed25519_message(message, signature_b64, &key), Ok(()));
        assert!(verify_ed25519_message(b"tampered", signature_b64, &key).is_err());
    }
}
