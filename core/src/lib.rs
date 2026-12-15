//! The core of File Cipher (doc/fcph_core.md): files and folders encrypted into files that tell
//! nothing, and decrypted with the key alone. Every capability is an api (`api.rs`); the window and
//! the command line are its clients.

pub mod api;
pub mod archive;
pub mod config;
pub mod format;
pub mod job;
pub mod kdf;
pub mod keygen;
pub mod suite;
pub mod util;
pub mod work;

/// the error of an answer: rust-common's (`{ code, message }`)
pub mod error {
    pub use common_error::*;
}
