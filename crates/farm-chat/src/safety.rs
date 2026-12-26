//! Sicherheitsnummern: aus den öffentlichen Signaturschlüsseln aller Geräte eines Spielers.
//! Alle Mitspieler sehen für denselben Spieler dieselbe Nummer; stimmt sie beim Vergleich (Treffen, Telefon) überein,
//! hat der Server keine fremden Schlüssel untergeschoben.

use sha2::{Digest, Sha256};

/// Kurzer Fingerabdruck eines Schlüssels (Hex), für die Erkennung von Schlüsselwechseln.
pub fn fingerprint(key: &[u8]) -> String {
    Sha256::digest(key).iter().take(16).map(|b| format!("{b:02x}")).collect()
}

/// Sicherheitsnummer eines Spielers: vier Gruppen à fünf Ziffern. `devices` sind (Gerät, Signaturschlüssel).
pub fn safety_number(player: &str, devices: &[(String, Vec<u8>)]) -> String {
    let mut sorted: Vec<&(String, Vec<u8>)> = devices.iter().collect();
    sorted.sort();
    let mut hash = Sha256::new();
    hash.update(b"farmeramania-sicherheitsnummer-v1\0");
    hash.update(player.as_bytes());
    for (device, key) in sorted {
        hash.update([0]);
        hash.update(device.as_bytes());
        hash.update((key.len() as u32).to_be_bytes());
        hash.update(key);
    }
    let digest = hash.finalize();
    digest
        .chunks(5)
        .take(4)
        .map(|c| {
            let n = c.iter().fold(0u64, |acc, b| (acc << 8) | u64::from(*b));
            format!("{:05}", n % 100_000)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_number_depends_on_every_key_but_not_on_the_order() {
        let a = ("0000000000000001".to_string(), vec![1, 2, 3]);
        let b = ("0000000000000002".to_string(), vec![4, 5, 6]);
        let n = safety_number("p1", &[a.clone(), b.clone()]);
        assert_eq!(n, safety_number("p1", &[b.clone(), a.clone()]));
        assert_ne!(n, safety_number("p1", &[a.clone(), ("0000000000000002".into(), vec![4, 5, 7])]));
        assert_ne!(n, safety_number("p2", &[a, b]));
        assert_eq!(n.len(), 23);
        assert!(n.split(' ').all(|g| g.len() == 5 && g.bytes().all(|c| c.is_ascii_digit())));
    }
}
