//! A key as typed made the keys of one file (doc/fcph_impl.md#from-the-key-typed-to-the-key-of-a-file):
//!
//! ```text
//! the key typed (any text) ─┐
//!                           ├─ stretching (slow on purpose) ──> the master of this file (64 bytes)
//! the salt of the file ─────┘                                        │
//!                                    HKDF-SHA-512, the algorithm's name ──> the key the algorithm takes
//! ```
//!
//! The salt is random and new for every file, so no two files share a key, and a nonce counted from
//! zero is never used twice under one key. Neither the way of stretching nor the algorithm is written
//! in the file: decrypting tries each (`format.rs`).

use hkdf::Hkdf;
use sha2::Sha512;
use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroizing;

use crate::error::{Result, external, invalid};
use crate::suite::Suite;

/// the master of a file: what stretching answers
pub const MASTER: usize = 64;

pub struct Kdf {
    pub id: &'static str,
    pub label: &'static str,
    /// what it costs whoever guesses keys, in a line
    pub note: &'static str,
    run: fn(&[u8], &[u8], &mut [u8]) -> Result<()>,
}

fn argon2id(memory_kib: u32, pass_count: u32, key: &[u8], salt: &[u8], out: &mut [u8]) -> Result<()> {
    let params = argon2::Params::new(memory_kib, pass_count, 1, Some(out.len())).map_err(|error| external(format!("Argon2 refused its parameters: {error}")))?;
    argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params)
        .hash_password_into(key, salt, out)
        .map_err(|error| external(format!("Argon2 failed (it needs {} MiB of memory): {error}", memory_kib / 1024)))
}

fn argon2id_standard(key: &[u8], salt: &[u8], out: &mut [u8]) -> Result<()> {
    argon2id(64 * 1024, 3, key, salt, out)
}

fn argon2id_strong(key: &[u8], salt: &[u8], out: &mut [u8]) -> Result<()> {
    argon2id(256 * 1024, 4, key, salt, out)
}

fn scrypt_standard(key: &[u8], salt: &[u8], out: &mut [u8]) -> Result<()> {
    let params = scrypt::Params::new(17, 8, 1).map_err(|_| external("scrypt refused its parameters"))?;
    scrypt::scrypt(key, salt, &params, out).map_err(|_| external("scrypt failed"))
}

fn pbkdf2_standard(key: &[u8], salt: &[u8], out: &mut [u8]) -> Result<()> {
    pbkdf2::pbkdf2_hmac::<Sha512>(key, salt, 600_000, out);
    Ok(())
}

/// every way of stretching, in the order they are offered and tried. As the algorithms: one may be
/// added, **none is ever changed or taken away** (the files stretched with it would no longer open).
pub const KDF_LIST: &[Kdf] = &[
    Kdf { id: "argon2id-64m", label: "Argon2id (64 MiB, 3 passes)", note: "The winner of the Password Hashing Competition: every guess needs 64 MiB of memory.", run: argon2id_standard },
    Kdf { id: "argon2id-256m", label: "Argon2id (256 MiB, 4 passes)", note: "Argon2id, several times as costly for whoever guesses; about a second for each file.", run: argon2id_strong },
    Kdf { id: "scrypt-128m", label: "scrypt (128 MiB)", note: "The memory-hard function before Argon2 (RFC 7914).", run: scrypt_standard },
    Kdf { id: "pbkdf2-sha512-600k", label: "PBKDF2-HMAC-SHA-512 (600,000 rounds)", note: "The oldest standard: time alone, no memory; weaker against special hardware.", run: pbkdf2_standard },
];

pub const KDF_DEFAULT: &str = "argon2id-64m";

pub fn kdf_of(id: &str) -> Result<&'static Kdf> {
    KDF_LIST.iter().find(|one| one.id == id).ok_or_else(|| invalid(format!("there is no way of stretching a key named {id}")))
}

/// the bytes of a key as typed: its text composed the same way on every system (NFC), so the same
/// letters typed on another machine are the same key; nothing else of it is touched (a space counts)
pub fn key_bytes(key: &str) -> Zeroizing<Vec<u8>> {
    Zeroizing::new(key.nfc().collect::<String>().into_bytes())
}

/// the master of one file: the key stretched with the file's salt
pub fn master(kdf: &Kdf, key: &[u8], salt: &[u8]) -> Result<Zeroizing<[u8; MASTER]>> {
    let mut out = Zeroizing::new([0u8; MASTER]);
    (kdf.run)(key, salt, &mut out[..])?;
    Ok(out)
}

/// the key an algorithm takes, of the master of a file: another for every algorithm
pub fn suite_key(master: &[u8; MASTER], suite: &Suite) -> Zeroizing<Vec<u8>> {
    let mut out = Zeroizing::new(vec![0u8; suite.key_len]);
    let info = format!("file-cipher 1 {}", suite.id);
    Hkdf::<Sha512>::from_prk(master).expect("the master is as long as a SHA-512").expand(info.as_bytes(), &mut out).expect("a key is far shorter than HKDF gives");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::suite::SUITE_LIST;

    #[test]
    fn stretching_depends_on_the_key_and_the_salt() {
        for kdf in KDF_LIST {
            let one = master(kdf, b"correct horse", &[1u8; 32]).unwrap();
            assert_eq!(*one, *master(kdf, b"correct horse", &[1u8; 32]).unwrap(), "{}: not the same twice", kdf.id);
            assert_ne!(*one, *master(kdf, b"correct horsf", &[1u8; 32]).unwrap(), "{}", kdf.id);
            assert_ne!(*one, *master(kdf, b"correct horse", &[2u8; 32]).unwrap(), "{}", kdf.id);
            assert_ne!(*one, [0u8; MASTER]);
        }
    }

    #[test]
    fn the_ways_of_stretching_answer_differently() {
        let list: Vec<_> = KDF_LIST.iter().map(|kdf| *master(kdf, b"key", &[7u8; 32]).unwrap()).collect();
        for (at, one) in list.iter().enumerate() {
            assert!(list[at + 1..].iter().all(|other| other != one));
        }
        assert!(kdf_of(KDF_DEFAULT).is_ok());
    }

    /// known answers, computed by other implementations: each way of stretching is the published
    /// function with the parameters its name says, and they never change (a file stretched today opens
    /// in ten years). A test that fails here means files already encrypted no longer open
    #[test]
    fn the_parameters_never_change() {
        let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
        let head_of = |id: &str| hex(&master(kdf_of(id).unwrap(), b"file cipher", b"0123456789abcdef0123456789abcdef").unwrap()[..8]);
        assert_eq!(head_of("argon2id-64m"), KNOWN[0]);
        assert_eq!(head_of("argon2id-256m"), KNOWN[1]);
        assert_eq!(head_of("scrypt-128m"), KNOWN[2]);
        assert_eq!(head_of("pbkdf2-sha512-600k"), KNOWN[3]);
    }
    /// the first 8 bytes of each, as the reference implementations answer (argon2-cffi, Python's hashlib)
    const KNOWN: [&str; 4] = ["5a22087934da7af8", "6476261d16e69615", "f1c13c6676aca190", "60b7f11a7a95b271"];

    #[test]
    fn every_algorithm_has_a_key_of_its_own() {
        let master = [5u8; MASTER];
        let list: Vec<_> = SUITE_LIST.iter().map(|suite| suite_key(&master, suite)).collect();
        for (at, one) in list.iter().enumerate() {
            assert_eq!(one.len(), SUITE_LIST[at].key_len);
            // the first 16 bytes differ between any two (keys of one length would else be the same key)
            assert!(list[at + 1..].iter().all(|other| other[..16] != one[..16]), "{}", SUITE_LIST[at].id);
        }
    }

    #[test]
    fn a_key_is_the_same_however_its_letters_were_composed() {
        // é as one letter, and as e with an accent after it
        assert_eq!(*key_bytes("caf\u{e9}"), *key_bytes("cafe\u{301}"));
        assert_ne!(*key_bytes("key "), *key_bytes("key"));
    }
}
