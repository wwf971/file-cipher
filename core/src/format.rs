//! The encrypted file (doc/fcph_impl.md#the-encrypted-file): bytes that, without the key, are not told
//! from random ones (doc/fcph_core.md#what-an-encrypted-file-never-tells).
//!
//! ```text
//! salt (32, random) │ head (64 + tag 16) │ unit 0 (65536 + tag 16) │ unit 1 │ … │ the last unit (what is left + tag 16)
//! ```
//!
//! - no mark, no version, no name of an algorithm or of a way of stretching, no nonce: nothing but the
//!   salt (random) and what the algorithm wrote (as random to whoever has no key);
//! - the head, encrypted: the version of this layout, how long what is inside is, how long it is with
//!   its padding. Decrypting tries every way of stretching and every algorithm on the head: the one
//!   whose tag holds is the one (a head is 64 bytes: trying all of them costs nothing beside the stretching);
//! - what is inside (`archive.rs`) is padded with zeros to a length that says little of it (`padded_len`)
//!   and cut into units of 65536 bytes, each encrypted with a nonce counted: the number of the unit and
//!   whether it is the last, so units cannot be reordered, repeated, dropped or the file cut short;
//! - a tag is 16 bytes for every algorithm, so the length of the file is the same whichever was used.

use std::io::{Read, Write};

use crate::error::{Result, external, refused};
use crate::kdf::{self, Kdf};
use crate::suite::{Cipher, NONCE, SUITE_LIST, Suite, TAG};

pub const SALT: usize = 32;
pub const HEAD: usize = 64;
pub const UNIT: usize = 65536;
/// what is inside is padded at least to this: a file of a few bytes says nothing of how few
pub const PAYLOAD_MIN: u64 = 4096;
/// the version of this layout, written inside the head (encrypted)
const VERSION: u8 = 1;
const MARK: &[u8; 4] = b"fcph";

const FLAG_MORE: u8 = 0;
const FLAG_LAST: u8 = 1;
const FLAG_HEAD: u8 = 2;

/// the nonce of a unit: its number, and what it is (one of many, the last, the head)
fn nonce_of(index: u64, flag: u8) -> [u8; NONCE] {
    let mut out = [0u8; NONCE];
    out[3..11].copy_from_slice(&index.to_be_bytes());
    out[11] = flag;
    out
}

/// the length what is inside is padded to (Padmé, of "Reducing Metadata Leakage from Encrypted Files
/// and Communication with PURBs", Nikitin et al., 2019): the last bits of the length rounded up so that
/// lengths fall into few classes; at most about 12% longer, and less the longer it is
pub fn padded_len(len: u64) -> u64 {
    let len = len.max(PAYLOAD_MIN);
    let high = 63 - len.leading_zeros() as u64; // floor(log2(len))
    let bits = 64 - high.leading_zeros() as u64; // floor(log2(high)) + 1
    let mask = (1u64 << (high - bits)) - 1;
    (len + mask) & !mask
}

/// how many units a padded length is cut into
fn unit_count(padded: u64) -> u64 {
    padded.div_ceil(UNIT as u64)
}

/// the length of the encrypted file holding this much (already padded): the same for every algorithm
pub fn file_len(padded: u64) -> u64 {
    (SALT + HEAD + TAG) as u64 + padded + unit_count(padded) * TAG as u64
}

fn random(out: &mut [u8]) -> Result<()> {
    getrandom::fill(out).map_err(|error| external(format!("the system gave no random bytes: {error}")))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Head {
    /// how long what is inside is
    pub payload_len: u64,
    /// how long it is with its padding
    pub padded_len: u64,
}

fn head_write(head: &Head) -> Result<[u8; HEAD]> {
    let mut out = [0u8; HEAD];
    // what is left of the head is random: it is encrypted either way, and nothing of it is known in advance
    random(&mut out)?;
    out[..4].copy_from_slice(MARK);
    out[4] = VERSION;
    out[8..16].copy_from_slice(&head.payload_len.to_le_bytes());
    out[16..24].copy_from_slice(&head.padded_len.to_le_bytes());
    Ok(out)
}

fn head_read(bytes: &[u8; HEAD]) -> Result<Head> {
    if &bytes[..4] != MARK {
        return Err(external("the head of the file is not one of this program"));
    }
    if bytes[4] != VERSION {
        return Err(refused(format!("the file was encrypted by a newer version of this program (layout {})", bytes[4])));
    }
    let payload_len = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
    let padded_len = u64::from_le_bytes(bytes[16..24].try_into().unwrap());
    if payload_len > padded_len || padded_len == 0 {
        return Err(external("the head of the file says lengths that cannot be"));
    }
    Ok(Head { payload_len, padded_len })
}

/// an encrypted file being written: what is inside goes in through `write`, in any pieces
pub struct Writer<W: Write> {
    out: W,
    cipher: Box<dyn Cipher>,
    head: Head,
    unit: Vec<u8>,
    index: u64,
    /// how much of what is inside was given so far
    given: u64,
}

impl<W: Write> Writer<W> {
    /// the salt drawn, the key stretched, the head written. `payload_len`: how long what is inside
    /// will be, to the byte (known before anything is written: `archive::plan`)
    pub fn start(mut out: W, key: &[u8], suite: &Suite, kdf: &Kdf, payload_len: u64) -> Result<Writer<W>> {
        let mut salt = [0u8; SALT];
        random(&mut salt)?;
        let master = kdf::master(kdf, key, &salt)?;
        let cipher = suite.cipher(&kdf::suite_key(&master, suite))?;
        let head = Head { payload_len, padded_len: padded_len(payload_len) };
        let mut head_bytes = head_write(&head)?;
        let tag = cipher.seal(&nonce_of(0, FLAG_HEAD), &mut head_bytes)?;
        out.write_all(&salt)?;
        out.write_all(&head_bytes)?;
        out.write_all(&tag)?;
        Ok(Writer { out, cipher, head, unit: Vec::with_capacity(UNIT), index: 0, given: 0 })
    }

    /// how long the file will be when finished
    pub fn file_len(&self) -> u64 {
        file_len(self.head.padded_len)
    }

    fn unit_flush(&mut self) -> Result<()> {
        let is_last = (self.index + 1) * UNIT as u64 >= self.head.padded_len;
        let tag = self.cipher.seal(&nonce_of(self.index, if is_last { FLAG_LAST } else { FLAG_MORE }), &mut self.unit)?;
        self.out.write_all(&self.unit)?;
        self.out.write_all(&tag)?;
        self.unit.clear();
        self.index += 1;
        Ok(())
    }

    fn put(&mut self, mut data: &[u8]) -> Result<()> {
        while !data.is_empty() {
            let room = UNIT - self.unit.len();
            let take = room.min(data.len());
            self.unit.extend_from_slice(&data[..take]);
            data = &data[take..];
            if self.unit.len() == UNIT {
                self.unit_flush()?;
            }
        }
        Ok(())
    }

    pub fn write(&mut self, data: &[u8]) -> Result<()> {
        self.given += data.len() as u64;
        if self.given > self.head.payload_len {
            return Err(external("more was read than was there when the encryption began: something changed meanwhile"));
        }
        self.put(data)
    }

    /// the padding written, the last unit closed; the file itself answered (to be flushed and put in place)
    pub fn finish(mut self) -> Result<W> {
        if self.given != self.head.payload_len {
            return Err(external("less was read than was there when the encryption began: something changed meanwhile"));
        }
        let zero = [0u8; 4096];
        let mut left = self.head.padded_len - self.head.payload_len;
        while left > 0 {
            let take = left.min(zero.len() as u64) as usize;
            self.put(&zero[..take])?;
            left -= take as u64;
        }
        if !self.unit.is_empty() {
            self.unit_flush()?;
        }
        Ok(self.out)
    }
}

/// what a key opened: which algorithm and which way of stretching it took
pub struct Opened<R: Read> {
    pub suite: &'static Suite,
    pub kdf: &'static Kdf,
    pub head: Head,
    input: R,
    cipher: Box<dyn Cipher>,
    index: u64,
    /// how much of the padded length was read so far
    done: u64,
    unit: Vec<u8>,
}

/// the key does not open the file. **Whether the key is wrong or the file is no encrypted file (or was
/// changed) cannot be told apart**: a file that said so would be a file that tells something
pub fn not_opened() -> crate::error::Error {
    refused("The key does not open this file. Either it is not the key the file was encrypted with, or the file is not an encrypted file of this program, or it was changed or cut short.")
}

/// a file opened with a key: every way of stretching of `kdf_order` tried in that order, every
/// algorithm on each. `file_len`: the length of the whole file. `is_stopped`: asked between the ways
/// of stretching (each takes a moment)
pub fn open<R: Read>(mut input: R, len: u64, key: &[u8], kdf_order: &[&'static Kdf], is_stopped: &dyn Fn() -> bool) -> Result<Opened<R>> {
    if len < file_len(PAYLOAD_MIN) {
        return Err(not_opened());
    }
    let mut salt = [0u8; SALT];
    input.read_exact(&mut salt)?;
    let mut head_sealed = [0u8; HEAD];
    input.read_exact(&mut head_sealed)?;
    let mut tag = [0u8; TAG];
    input.read_exact(&mut tag)?;
    for kdf in kdf_order {
        if is_stopped() {
            return Err(stopped());
        }
        let master = kdf::master(kdf, key, &salt)?;
        for suite in SUITE_LIST {
            let cipher = suite.cipher(&kdf::suite_key(&master, suite))?;
            let mut head_bytes = head_sealed;
            if cipher.open(&nonce_of(0, FLAG_HEAD), &mut head_bytes, &tag).is_err() {
                continue;
            }
            let head = head_read(&head_bytes)?;
            if file_len(head.padded_len) != len {
                return Err(external("The key opens this file, but the file is not as long as it was made: it was cut short or something was added to it."));
            }
            return Ok(Opened { suite, kdf, head, input, cipher, index: 0, done: 0, unit: Vec::with_capacity(UNIT + TAG) });
        }
    }
    Err(not_opened())
}

pub fn stopped() -> crate::error::Error {
    crate::error::conflict("stopped")
}

impl<R: Read> Opened<R> {
    /// the next piece of what is inside (never of the padding), or `None` at its end. Every unit is
    /// read and its tag checked to the end of the file, the padding too
    pub fn next(&mut self) -> Result<Option<&[u8]>> {
        loop {
            if self.done >= self.head.padded_len {
                return Ok(None);
            }
            let plain = (self.head.padded_len - self.done).min(UNIT as u64) as usize;
            self.unit.resize(plain + TAG, 0);
            self.input.read_exact(&mut self.unit).map_err(|error| external(format!("the file could not be read to its end: {error}")))?;
            let tag: [u8; TAG] = self.unit[plain..].try_into().unwrap();
            self.unit.truncate(plain);
            let is_last = self.done + plain as u64 >= self.head.padded_len;
            self.cipher
                .open(&nonce_of(self.index, if is_last { FLAG_LAST } else { FLAG_MORE }), &mut self.unit, &tag)
                .map_err(|_| external(format!("The file was changed after it was encrypted (its part {} does not hold).", self.index + 1)))?;
            let start = self.done;
            self.done += plain as u64;
            self.index += 1;
            // how much of this unit is what is inside (the rest is padding)
            let inside = self.head.payload_len.saturating_sub(start).min(plain as u64) as usize;
            if inside > 0 {
                return Ok(Some(&self.unit[..inside]));
            }
        }
    }

    /// how much of the file was read so far, of `file_len`
    pub fn read_len(&self) -> u64 {
        (SALT + HEAD + TAG) as u64 + self.done + self.index * TAG as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kdf::{KDF_LIST, kdf_of};
    use crate::suite::suite_of;

    /// the cheapest way of stretching, for the tests that are not about stretching
    fn fast() -> &'static Kdf {
        kdf_of("pbkdf2-sha512-600k").unwrap()
    }

    fn encrypt(payload: &[u8], key: &[u8], suite: &Suite, kdf: &Kdf) -> Vec<u8> {
        let mut writer = Writer::start(Vec::new(), key, suite, kdf, payload.len() as u64).unwrap();
        // in pieces of uneven lengths
        for piece in payload.chunks(50_000) {
            writer.write(piece).unwrap();
        }
        writer.finish().unwrap()
    }

    fn decrypt(file: &[u8], key: &[u8]) -> Result<(Vec<u8>, &'static str, &'static str)> {
        let order: Vec<&'static Kdf> = KDF_LIST.iter().collect();
        let mut opened = open(file, file.len() as u64, key, &order, &|| false)?;
        let mut out = Vec::new();
        while let Some(piece) = opened.next()? {
            out.extend_from_slice(piece);
        }
        Ok((out, opened.suite.id, opened.kdf.id))
    }

    fn payload_of(len: usize) -> Vec<u8> {
        (0..len).map(|at| (at % 251) as u8).collect()
    }

    #[test]
    fn padding_is_small_and_never_shorter() {
        assert_eq!(padded_len(0), PAYLOAD_MIN);
        assert_eq!(padded_len(1), PAYLOAD_MIN);
        for len in [4096u64, 4097, 5000, 65535, 65536, 65537, 1_000_000, 123_456_789, 10_000_000_000, 1 << 40] {
            let padded = padded_len(len);
            assert!(padded >= len);
            assert!((padded - len) as f64 <= len as f64 * 0.12, "{len} -> {padded}");
            // padded again, it stays
            assert_eq!(padded_len(padded), padded);
        }
        // lengths near each other fall into the same class
        assert_eq!(padded_len(1_000_000), padded_len(1_000_001));
    }

    #[test]
    fn every_algorithm_is_found_by_the_key_alone() {
        let payload = payload_of(100_000);
        for suite in SUITE_LIST {
            let file = encrypt(&payload, b"the key", suite, fast());
            let (out, suite_id, kdf_id) = decrypt(&file, b"the key").unwrap_or_else(|error| panic!("{}: {}", suite.id, error.message));
            assert_eq!(out, payload, "{}", suite.id);
            assert_eq!((suite_id, kdf_id), (suite.id, "pbkdf2-sha512-600k"));
        }
    }

    #[test]
    fn every_way_of_stretching_is_found_by_the_key_alone() {
        let payload = payload_of(10);
        for kdf in KDF_LIST {
            let file = encrypt(&payload, b"the key", suite_of("chacha20-poly1305").unwrap(), kdf);
            let (out, _, kdf_id) = decrypt(&file, b"the key").unwrap();
            assert_eq!(out, payload);
            assert_eq!(kdf_id, kdf.id);
        }
    }

    /// doc/fcph_core.md#what-an-encrypted-file-never-tells: the length of a file says nothing of the algorithm
    #[test]
    fn the_length_is_the_same_for_every_algorithm() {
        for len in [0usize, 1, 4096, 4097, 65536, 65537, 200_000] {
            let payload = payload_of(len);
            let want = file_len(padded_len(len as u64));
            for suite in SUITE_LIST {
                assert_eq!(encrypt(&payload, b"k", suite, fast()).len() as u64, want, "{} at {len}", suite.id);
            }
        }
    }

    /// … and no byte of it is the same from file to file: no mark, no version, no name, at any place
    #[test]
    fn no_byte_is_fixed() {
        let payload = vec![0u8; 5000];
        let file_list: Vec<Vec<u8>> = SUITE_LIST.iter().flat_map(|suite| [encrypt(&payload, b"k", suite, fast()), encrypt(&payload, b"k", suite, fast())]).collect();
        let len = file_list[0].len();
        for at in 0..len {
            let first = file_list[0][at];
            assert!(file_list.iter().any(|file| file[at] != first), "the byte at {at} is {first} in every file");
        }
        // the same thing encrypted twice with the same key and algorithm shares nothing
        assert_ne!(file_list[0], file_list[1]);
        // and its bytes are spread as random ones are (a file of zeros inside): each value near 1/256
        let mut count = [0u32; 256];
        for file in &file_list {
            for byte in file {
                count[*byte as usize] += 1;
            }
        }
        let expect = (file_list.len() * len) as f64 / 256.0;
        let chi: f64 = count.iter().map(|one| (*one as f64 - expect).powi(2) / expect).sum();
        // 255 degrees of freedom: above 400 once in tens of millions of runs
        assert!(chi < 400.0, "the bytes are not spread evenly: chi² {chi}");
    }

    #[test]
    fn a_wrong_key_and_a_file_of_another_kind_answer_alike() {
        let file = encrypt(&payload_of(100), b"the key", suite_of("aes-256-gcm").unwrap(), fast());
        let wrong = decrypt(&file, b"the kez").unwrap_err();
        let other = decrypt(&vec![7u8; file.len()], b"the key").unwrap_err();
        assert_eq!(wrong, other);
        assert_eq!(wrong, not_opened());
        assert_eq!(decrypt(&[1, 2, 3], b"the key").unwrap_err(), not_opened());
    }

    #[test]
    fn a_file_changed_cut_or_extended_is_refused() {
        let payload = payload_of(150_000);
        let file = encrypt(&payload, b"the key", suite_of("aes-256-gcm").unwrap(), fast());
        // a byte of a unit
        let mut changed = file.clone();
        changed[file.len() / 2] ^= 1;
        assert!(decrypt(&changed, b"the key").is_err());
        // a byte of the padding (what is inside was read whole before it: refused all the same)
        let mut padding = file.clone();
        let last = padding.len() - TAG - 1;
        padding[last] ^= 1;
        assert!(decrypt(&padding, b"the key").is_err());
        // cut short, by a byte and by a unit; something added
        assert!(decrypt(&file[..file.len() - 1], b"the key").is_err());
        assert!(decrypt(&file[..file.len() - (UNIT + TAG)], b"the key").is_err());
        let mut longer = file.clone();
        longer.push(0);
        assert!(decrypt(&longer, b"the key").is_err());
        // two units swapped
        let start = SALT + HEAD + TAG;
        let mut swapped = file.clone();
        let (one, two) = (file[start..start + UNIT + TAG].to_vec(), file[start + UNIT + TAG..start + 2 * (UNIT + TAG)].to_vec());
        swapped[start..start + UNIT + TAG].copy_from_slice(&two);
        swapped[start + UNIT + TAG..start + 2 * (UNIT + TAG)].copy_from_slice(&one);
        assert!(decrypt(&swapped, b"the key").is_err());
        assert_eq!(decrypt(&file, b"the key").unwrap().0, payload);
    }

    #[test]
    fn what_is_inside_must_be_as_long_as_said() {
        let suite = suite_of("aes-256-gcm").unwrap();
        let mut writer = Writer::start(Vec::new(), b"k", suite, fast(), 10).unwrap();
        assert!(writer.write(&[0u8; 11]).is_err());
        let mut writer = Writer::start(Vec::new(), b"k", suite, fast(), 10).unwrap();
        writer.write(&[0u8; 9]).unwrap();
        assert!(writer.finish().is_err());
    }
}
