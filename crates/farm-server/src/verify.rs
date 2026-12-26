//! Prüft Absender-Signaturen gemeldeter Nachrichten (ML-DSA-44, FIPS 204), wie sie die MLS-Suite des Dorfplatzes nutzt.

use farm_session::village::unb64;
use ml_dsa::{EncodedSignature, EncodedVerifyingKey, MlDsa44, Signature, Verifier, VerifyingKey};

/// `true`, wenn `signature` (Base64) eine gültige Signatur von `key` (Base64) über `message` ist.
pub fn ml_dsa44(key: &str, message: &[u8], signature: &str) -> bool {
    let (Some(key), Some(signature)) = (unb64(key), unb64(signature)) else { return false };
    let Ok(key) = <&EncodedVerifyingKey<MlDsa44>>::try_from(key.as_slice()) else { return false };
    let Ok(signature) = <&EncodedSignature<MlDsa44>>::try_from(signature.as_slice()) else { return false };
    let Some(signature) = Signature::<MlDsa44>::decode(signature) else { return false };
    VerifyingKey::<MlDsa44>::decode(key).verify(message, &signature).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use farm_session::village::b64;
    use ml_dsa::{Generate, Keypair, Signer, SigningKey};

    #[test]
    fn genuine_signatures_pass_and_forgeries_fail() {
        let sk = SigningKey::<MlDsa44>::generate();
        let pk = b64(&sk.verifying_key().encode());
        let sig = b64(&sk.sign(b"Moin").encode());
        assert!(ml_dsa44(&pk, b"Moin", &sig));
        assert!(!ml_dsa44(&pk, b"Moin!", &sig), "anderer Text");
        let other = b64(&SigningKey::<MlDsa44>::generate().verifying_key().encode());
        assert!(!ml_dsa44(&other, b"Moin", &sig), "anderer Schlüssel");
        assert!(!ml_dsa44("%%%", b"Moin", &sig));
        assert!(!ml_dsa44(&pk, b"Moin", "AAAA"));
    }
}
