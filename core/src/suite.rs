//! The algorithms (doc/fcph_impl.md#the-algorithms): each a way of encrypting one unit of a file under
//! a key of that file alone, with a nonce counted (never random, never kept in the file) and a tag of
//! 16 bytes, whatever the algorithm. An encrypted file says nothing of which was used: every one takes
//! the same room (doc/fcph_core.md#what-an-encrypted-file-never-tells).
//!
//! Three families:
//! - **authenticated ciphers** as they are published (AES-GCM, ChaCha20-Poly1305, …);
//! - **a block or stream cipher counted** (CTR), authenticated by HMAC-SHA-512 over what it wrote
//!   (encrypt, then authenticate);
//! - **cascades**: several ciphers one after another, each with a key of its own, authenticated the same way.

use std::marker::PhantomData;

use aead::{AeadCore, AeadInOut};
use cipher::consts::{U12, U16};
use cipher::{BlockCipherEncrypt, BlockSizeUser, KeyInit, KeyIvInit, StreamCipher, StreamCipherCoreWrapper};
use hmac::{Hmac, Mac};
use sha2::Sha512;
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use crate::error::{Result, external, invalid};

/// the tag of every unit, whatever the algorithm
pub const TAG: usize = 16;
/// the nonce a unit is counted by (`format.rs`), put into the room each algorithm has for its own
pub const NONCE: usize = 12;
/// the key authenticating a counted cipher or a cascade (HMAC-SHA-512)
const MAC_KEY: usize = 64;
/// the key of each cipher of a cascade: 256 bits, every one of them (a cipher taking keys of several
/// lengths says its shortest as its own, so the length is said here)
const LAYER_KEY: usize = 32;

/// a unit that the key does not open: a wrong key, another algorithm, or bytes changed
#[derive(Debug)]
pub struct Unauthentic;

/// an algorithm holding the key of one file
pub trait Cipher: Send + Sync {
    /// the unit encrypted where it lies; its tag answered
    fn seal(&self, nonce: &[u8; NONCE], data: &mut [u8]) -> Result<[u8; TAG]>;
    /// the unit decrypted where it lies when its tag holds; refused, the unit is left as rubbish
    fn open(&self, nonce: &[u8; NONCE], data: &mut [u8], tag: &[u8; TAG]) -> std::result::Result<(), Unauthentic>;
}

pub struct Suite {
    pub id: &'static str,
    pub label: &'static str,
    /// aead | counted | cascade
    pub family: &'static str,
    /// the bytes of key it takes (a cascade: every cipher's, then the authenticating key)
    pub key_len: usize,
    /// how strong its key is, in bits (the weakest of its parts)
    pub key_bits: u32,
    /// what it is, in a line
    pub note: &'static str,
    make: fn(&[u8]) -> Result<Box<dyn Cipher>>,
}

impl Suite {
    /// the algorithm holding a key of exactly `key_len` bytes
    pub fn cipher(&self, key: &[u8]) -> Result<Box<dyn Cipher>> {
        if key.len() != self.key_len {
            return Err(invalid(format!("{} takes a key of {} bytes, not {}", self.id, self.key_len, key.len())));
        }
        (self.make)(key)
    }
}

// ---- authenticated ciphers ----

struct Authenticated<A>(A);

fn nonce_of<A: AeadCore>(nonce: &[u8; NONCE]) -> aead::Nonce<A> {
    let mut out = aead::Nonce::<A>::default();
    out[..NONCE].copy_from_slice(nonce);
    out
}

impl<A: AeadInOut + Send + Sync> Cipher for Authenticated<A> {
    fn seal(&self, nonce: &[u8; NONCE], data: &mut [u8]) -> Result<[u8; TAG]> {
        let tag = self.0.encrypt_inout_detached(&nonce_of::<A>(nonce), &[], data.into()).map_err(|_| external("the algorithm refused a unit"))?;
        let mut out = [0u8; TAG];
        out.copy_from_slice(&tag);
        Ok(out)
    }

    fn open(&self, nonce: &[u8; NONCE], data: &mut [u8], tag: &[u8; TAG]) -> std::result::Result<(), Unauthentic> {
        let mut tag_own = aead::Tag::<A>::default();
        tag_own.copy_from_slice(tag);
        self.0.decrypt_inout_detached(&nonce_of::<A>(nonce), &[], data.into(), &tag_own).map_err(|_| Unauthentic)
    }
}

fn authenticated<A: AeadInOut + KeyInit + Send + Sync + 'static>(key: &[u8]) -> Result<Box<dyn Cipher>> {
    Ok(Box::new(Authenticated(A::new_from_slice(key).map_err(|_| invalid("the key is of the wrong length"))?)))
}

// ---- counted ciphers and cascades, authenticated by HMAC ----

/// one cipher of a cascade: its keystream over a unit
trait Layer: Send + Sync {
    fn apply(&self, nonce: &[u8; NONCE], data: &mut [u8]);
}

struct Stream<C> {
    key: Zeroizing<Vec<u8>>,
    kind: PhantomData<fn() -> C>,
}

impl<C: KeyIvInit + StreamCipher> Layer for Stream<C> {
    fn apply(&self, nonce: &[u8; NONCE], data: &mut [u8]) {
        // the unit's nonce first, the rest the cipher's own count from zero (a unit is far shorter
        // than what the smallest count holds)
        let mut iv = vec![0u8; C::iv_size()];
        iv[..NONCE].copy_from_slice(nonce);
        let mut cipher = C::new_from_slices(&self.key, &iv).unwrap_or_else(|_| panic!("{} takes no key of {} bytes with a nonce of {}", std::any::type_name::<C>(), self.key.len(), iv.len()));
        cipher.apply_keystream(data);
    }
}

fn stream<C: KeyIvInit + StreamCipher + 'static>(key: &[u8], at: &mut usize) -> Box<dyn Layer> {
    let out = Stream::<C> { key: Zeroizing::new(key[*at..*at + LAYER_KEY].to_vec()), kind: PhantomData };
    *at += LAYER_KEY;
    Box::new(out)
}

/// a block cipher counted (CTR, the count in the last four bytes of its block, big end first)
struct Counted<B> {
    key: Zeroizing<Vec<u8>>,
    kind: PhantomData<fn() -> B>,
}

impl<B: BlockCipherEncrypt + BlockSizeUser<BlockSize = U16> + KeyInit> Layer for Counted<B> {
    fn apply(&self, nonce: &[u8; NONCE], data: &mut [u8]) {
        let mut iv = [0u8; 16];
        iv[..NONCE].copy_from_slice(nonce);
        // the block cipher takes the whole key (one taking keys of several lengths is not cut to its shortest)
        let core = ctr::CtrCore::<B, ctr::flavors::Ctr128BE>::new_from_slices(&self.key, &iv)
            .unwrap_or_else(|_| panic!("{} takes no key of {} bytes", std::any::type_name::<B>(), self.key.len()));
        StreamCipherCoreWrapper::from_core(core).apply_keystream(data);
    }
}

fn counted<B: BlockCipherEncrypt + BlockSizeUser<BlockSize = U16> + KeyInit + 'static>(key: &[u8], at: &mut usize) -> Box<dyn Layer> {
    let out = Counted::<B> { key: Zeroizing::new(key[*at..*at + LAYER_KEY].to_vec()), kind: PhantomData };
    *at += LAYER_KEY;
    Box::new(out)
}

struct Cascade {
    layer_list: Vec<Box<dyn Layer>>,
    mac_key: Zeroizing<Vec<u8>>,
}

impl Cascade {
    fn tag(&self, nonce: &[u8; NONCE], data: &[u8]) -> [u8; TAG] {
        let mut mac = <Hmac<Sha512> as KeyInit>::new_from_slice(&self.mac_key).expect("HMAC takes a key of any length");
        mac.update(nonce);
        mac.update(data);
        let whole = mac.finalize().into_bytes();
        let mut out = [0u8; TAG];
        out.copy_from_slice(&whole[..TAG]);
        out
    }
}

impl Cipher for Cascade {
    fn seal(&self, nonce: &[u8; NONCE], data: &mut [u8]) -> Result<[u8; TAG]> {
        for layer in &self.layer_list {
            layer.apply(nonce, data);
        }
        Ok(self.tag(nonce, data))
    }

    fn open(&self, nonce: &[u8; NONCE], data: &mut [u8], tag: &[u8; TAG]) -> std::result::Result<(), Unauthentic> {
        // authenticated before anything is decrypted
        if !bool::from(self.tag(nonce, data).ct_eq(tag)) {
            return Err(Unauthentic);
        }
        for layer in self.layer_list.iter().rev() {
            layer.apply(nonce, data);
        }
        Ok(())
    }
}

/// a cascade of the ciphers named, in the order they are applied; its key: theirs in that order, then
/// the authenticating key
macro_rules! cascade {
    ($name:ident, $( $layer:expr ),+ ) => {
        fn $name(key: &[u8]) -> Result<Box<dyn Cipher>> {
            let mut at = 0;
            let layer_list: Vec<Box<dyn Layer>> = vec![ $( $layer(key, &mut at) ),+ ];
            Ok(Box::new(Cascade { layer_list, mac_key: Zeroizing::new(key[at..].to_vec()) }))
        }
    };
}

cascade!(aes_ctr, counted::<aes::Aes256>);
cascade!(serpent_ctr, counted::<serpent::Serpent>);
cascade!(twofish_ctr, counted::<twofish::Twofish>);
cascade!(camellia_ctr, counted::<camellia::Camellia256>);
cascade!(kuznyechik_ctr, counted::<kuznyechik::Kuznyechik>);
cascade!(xsalsa20, stream::<salsa20::XSalsa20>);
cascade!(aes_twofish, counted::<aes::Aes256>, counted::<twofish::Twofish>);
cascade!(aes_twofish_serpent, counted::<aes::Aes256>, counted::<twofish::Twofish>, counted::<serpent::Serpent>);
cascade!(serpent_twofish_aes, counted::<serpent::Serpent>, counted::<twofish::Twofish>, counted::<aes::Aes256>);
cascade!(camellia_kuznyechik, counted::<camellia::Camellia256>, counted::<kuznyechik::Kuznyechik>);
cascade!(chacha20_aes, stream::<chacha20::ChaCha20>, counted::<aes::Aes256>);


/// every algorithm, in the order they are offered. An id is what a setting and an api name; it is
/// never written in a file, so one may be added at any time. **One taken away or changed makes the
/// files encrypted with it unreadable**: an algorithm stays as it is for good.
pub const SUITE_LIST: &[Suite] = &[
    Suite { id: "aes-256-gcm", label: "AES-256-GCM", family: "aead", key_len: 32, key_bits: 256, note: "The standard of NIST; the fastest where the processor has AES instructions.", make: authenticated::<aes_gcm::Aes256Gcm> },
    Suite { id: "chacha20-poly1305", label: "ChaCha20-Poly1305", family: "aead", key_len: 32, key_bits: 256, note: "The cipher of TLS and SSH beside AES; fast on any processor.", make: authenticated::<chacha20poly1305::ChaCha20Poly1305> },
    Suite { id: "xchacha20-poly1305", label: "XChaCha20-Poly1305", family: "aead", key_len: 32, key_bits: 256, note: "ChaCha20-Poly1305 with a longer nonce.", make: authenticated::<chacha20poly1305::XChaCha20Poly1305> },
    Suite { id: "aes-256-gcm-siv", label: "AES-256-GCM-SIV", family: "aead", key_len: 32, key_bits: 256, note: "AES-GCM that stays safe when a nonce repeats (RFC 8452).", make: authenticated::<aes_gcm_siv::Aes256GcmSiv> },
    Suite { id: "aes-256-siv", label: "AES-256-SIV", family: "aead", key_len: 64, key_bits: 256, note: "AES counted and authenticated by CMAC, safe when a nonce repeats (RFC 5297).", make: authenticated::<aes_siv::Aes256SivAead> },
    Suite { id: "aes-256-ocb3", label: "AES-256-OCB3", family: "aead", key_len: 32, key_bits: 256, note: "AES in one pass over the data (RFC 7253).", make: authenticated::<ocb3::Ocb3<aes::Aes256, U12, U16>> },
    Suite { id: "aes-256-eax", label: "AES-256-EAX", family: "aead", key_len: 32, key_bits: 256, note: "AES counted and authenticated by OMAC.", make: authenticated::<eax::Eax<aes::Aes256, U16>> },
    Suite { id: "aes-256-ccm", label: "AES-256-CCM", family: "aead", key_len: 32, key_bits: 256, note: "AES counted and authenticated by CBC-MAC (the mode of Wi-Fi and Bluetooth).", make: authenticated::<ccm::Ccm<aes::Aes256, U16, U12>> },
    Suite { id: "deoxys-ii-256", label: "Deoxys-II-256", family: "aead", key_len: 32, key_bits: 256, note: "The choice of the CAESAR competition for defence in depth.", make: authenticated::<deoxys::DeoxysII256> },
    Suite { id: "ascon-aead128", label: "Ascon-AEAD128", family: "aead", key_len: 16, key_bits: 128, note: "The lightweight standard of NIST (SP 800-232); a key of 128 bits.", make: authenticated::<ascon_aead::AsconAead128> },
    Suite { id: "camellia-256-gcm", label: "Camellia-256-GCM", family: "aead", key_len: 32, key_bits: 256, note: "Camellia (Japan, CRYPTREC and ISO) in the mode of AES-GCM.", make: authenticated::<aes_gcm::AesGcm<camellia::Camellia256, U12>> },
    Suite { id: "sm4-gcm", label: "SM4-GCM", family: "aead", key_len: 16, key_bits: 128, note: "SM4 (the standard of China) in the mode of AES-GCM; a key of 128 bits.", make: authenticated::<aes_gcm::AesGcm<sm4::Sm4, U12>> },
    Suite { id: "aes-256-ctr-hmac", label: "AES-256-CTR + HMAC-SHA-512", family: "counted", key_len: 32 + MAC_KEY, key_bits: 256, note: "AES counted, authenticated by HMAC: the classic pair.", make: aes_ctr },
    Suite { id: "serpent-256-ctr-hmac", label: "Serpent-256-CTR + HMAC-SHA-512", family: "counted", key_len: 32 + MAC_KEY, key_bits: 256, note: "Serpent, the most conservative finalist of the AES contest.", make: serpent_ctr },
    Suite { id: "twofish-256-ctr-hmac", label: "Twofish-256-CTR + HMAC-SHA-512", family: "counted", key_len: 32 + MAC_KEY, key_bits: 256, note: "Twofish, a finalist of the AES contest.", make: twofish_ctr },
    Suite { id: "camellia-256-ctr-hmac", label: "Camellia-256-CTR + HMAC-SHA-512", family: "counted", key_len: 32 + MAC_KEY, key_bits: 256, note: "Camellia counted, authenticated by HMAC.", make: camellia_ctr },
    Suite { id: "kuznyechik-ctr-hmac", label: "Kuznyechik-CTR + HMAC-SHA-512", family: "counted", key_len: 32 + MAC_KEY, key_bits: 256, note: "Kuznyechik (the standard of Russia, GOST R 34.12-2015).", make: kuznyechik_ctr },
    Suite { id: "xsalsa20-hmac", label: "XSalsa20 + HMAC-SHA-512", family: "counted", key_len: 32 + MAC_KEY, key_bits: 256, note: "XSalsa20, the stream cipher of NaCl.", make: xsalsa20 },
    Suite { id: "aes-twofish", label: "AES, then Twofish", family: "cascade", key_len: 64 + MAC_KEY, key_bits: 256, note: "Two ciphers, each with its own key: broken only when both are.", make: aes_twofish },
    Suite { id: "aes-twofish-serpent", label: "AES, then Twofish, then Serpent", family: "cascade", key_len: 96 + MAC_KEY, key_bits: 256, note: "Three finalists of the AES contest, each with its own key.", make: aes_twofish_serpent },
    Suite { id: "serpent-twofish-aes", label: "Serpent, then Twofish, then AES", family: "cascade", key_len: 96 + MAC_KEY, key_bits: 256, note: "The same three, the other way round.", make: serpent_twofish_aes },
    Suite { id: "camellia-kuznyechik", label: "Camellia, then Kuznyechik", family: "cascade", key_len: 64 + MAC_KEY, key_bits: 256, note: "Two standards of two countries, each with its own key.", make: camellia_kuznyechik },
    Suite { id: "chacha20-aes", label: "ChaCha20, then AES", family: "cascade", key_len: 64 + MAC_KEY, key_bits: 256, note: "A stream cipher and a block cipher of unrelated designs.", make: chacha20_aes },
];

pub const SUITE_DEFAULT: &str = "aes-256-gcm";

pub fn suite_of(id: &str) -> Result<&'static Suite> {
    SUITE_LIST.iter().find(|one| one.id == id).ok_or_else(|| invalid(format!("there is no algorithm {id}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_of(suite: &Suite, fill: u8) -> Vec<u8> {
        (0..suite.key_len).map(|at| fill.wrapping_add(at as u8)).collect()
    }

    #[test]
    fn every_algorithm_opens_what_it_encrypted() {
        let nonce = [3u8; NONCE];
        for suite in SUITE_LIST {
            let cipher = suite.cipher(&key_of(suite, 1)).unwrap_or_else(|error| panic!("{}: {}", suite.id, error.message));
            for len in [0usize, 1, 15, 16, 17, 64, 1000, 65536] {
                let plain: Vec<u8> = (0..len).map(|at| (at * 7) as u8).collect();
                let mut data = plain.clone();
                let tag = cipher.seal(&nonce, &mut data).unwrap_or_else(|error| panic!("{} at {len} bytes: {}", suite.id, error.message));
                if len >= 16 {
                    assert_ne!(data, plain, "{} left {len} bytes as they were", suite.id);
                }
                cipher.open(&nonce, &mut data, &tag).unwrap_or_else(|_| panic!("{} did not open {len} bytes", suite.id));
                assert_eq!(data, plain, "{} at {len} bytes", suite.id);
            }
        }
    }

    #[test]
    fn a_change_anywhere_is_refused() {
        let nonce = [9u8; NONCE];
        for suite in SUITE_LIST {
            let cipher = suite.cipher(&key_of(suite, 1)).unwrap();
            let mut data = vec![5u8; 300];
            let tag = cipher.seal(&nonce, &mut data).unwrap();
            // a byte of the unit
            let mut changed = data.clone();
            changed[150] ^= 1;
            assert!(cipher.open(&nonce, &mut changed, &tag).is_err(), "{}: a changed byte opened", suite.id);
            // a byte of the tag
            let mut tag_changed = tag;
            tag_changed[0] ^= 1;
            assert!(cipher.open(&nonce, &mut data.clone(), &tag_changed).is_err(), "{}: a changed tag opened", suite.id);
            // another nonce (a unit put at another place)
            assert!(cipher.open(&[8u8; NONCE], &mut data.clone(), &tag).is_err(), "{}: another nonce opened", suite.id);
            // another key
            let other = suite.cipher(&key_of(suite, 2)).unwrap();
            assert!(other.open(&nonce, &mut data.clone(), &tag).is_err(), "{}: another key opened", suite.id);
        }
    }

    #[test]
    fn the_ids_are_distinct_and_the_key_lengths_right() {
        for (at, suite) in SUITE_LIST.iter().enumerate() {
            assert!(SUITE_LIST[at + 1..].iter().all(|other| other.id != suite.id && other.label != suite.label), "{} twice", suite.id);
            assert!(suite.cipher(&vec![0u8; suite.key_len + 1]).is_err());
            assert!(["aead", "counted", "cascade"].contains(&suite.family));
        }
        assert!(suite_of(SUITE_DEFAULT).is_ok());
    }

    /// every byte of a key counts (a cipher given a shorter key than it is said to have would open
    /// under a key differing in the bytes it never read)
    #[test]
    fn every_byte_of_the_key_counts() {
        let nonce = [1u8; NONCE];
        for suite in SUITE_LIST {
            let key = key_of(suite, 1);
            let plain = vec![5u8; 100];
            let mut data = plain.clone();
            let tag = suite.cipher(&key).unwrap().seal(&nonce, &mut data).unwrap();
            for at in 0..key.len() {
                let mut other = key.clone();
                other[at] ^= 0x80;
                // refused, or (a cascade whose authenticating key is the same) opened as rubbish
                let mut opened = data.clone();
                let is_refused = suite.cipher(&other).unwrap().open(&nonce, &mut opened, &tag).is_err();
                assert!(is_refused || opened != plain, "{}: byte {at} of the key is not read", suite.id);
            }
        }
    }

    /// two units under one key and two nonces share no keystream: what tells them apart is the nonce alone
    #[test]
    fn a_nonce_gives_another_keystream() {
        for suite in SUITE_LIST {
            let cipher = suite.cipher(&key_of(suite, 1)).unwrap();
            let (mut one, mut two) = (vec![0u8; 64], vec![0u8; 64]);
            cipher.seal(&[0u8; NONCE], &mut one).unwrap();
            let mut next = [0u8; NONCE];
            next[NONCE - 2] = 1;
            cipher.seal(&next, &mut two).unwrap();
            assert_ne!(one, two, "{}", suite.id);
        }
    }
}
