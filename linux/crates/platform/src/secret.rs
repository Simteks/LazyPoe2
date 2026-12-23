//! What Windows' DPAPI does for upstream: a secret (the trade site's login) kept encrypted in its
//! file, for this user alone. The key is made at first use, in a file of its own only the user may
//! read, away from the settings folder: a copy or a backup of the settings can't be read without it.
//! As with DPAPI, the user's own programs could decrypt it.

use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::rand::{SecureRandom, SystemRandom};

const KEY_LEN: usize = 32;

fn key_file() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let data = var("XDG_DATA_HOME").or_else(|| Some(var("HOME")?.join(".local/share")))?;
    Some(data.join("lazypoe2-secret").join("key"))
}

fn random<const N: usize>() -> Option<[u8; N]> {
    let mut bytes = [0; N];
    SystemRandom::new().fill(&mut bytes).ok()?;
    Some(bytes)
}

fn read_key(file: &Path) -> std::io::Result<[u8; KEY_LEN]> {
    let mut key = [0; KEY_LEN];
    File::open(file)?.read_exact(&mut key)?;
    Ok(key)
}

/// The key in `file`; `make`: a new one when there is none.
fn key(file: &Path, make: bool) -> Option<LessSafeKey> {
    let bytes = match read_key(file) {
        Ok(key) => key,
        // Unreadable, or cut short (nothing can be decrypted with it any more): only a new secret makes another.
        Err(e) if make && matches!(e.kind(), ErrorKind::NotFound | ErrorKind::UnexpectedEof) => {
            let key = random::<KEY_LEN>()?;
            let folder = file.parent()?;
            DirBuilder::new().recursive(true).mode(0o700).create(folder).ok()?;
            // Whole or not at all, and never readable by others, even for a moment.
            let new = file.with_extension(format!("{}.tmp", std::process::id()));
            let written = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&new)
                .and_then(|mut f| f.write_all(&key).and_then(|()| f.sync_all()))
                .and_then(|()| std::fs::rename(&new, file));
            if written.is_err() {
                let _ = std::fs::remove_file(&new);
                return None;
            }
            key
        }
        Err(_) => return None,
    };
    Some(LessSafeKey::new(UnboundKey::new(&CHACHA20_POLY1305, &bytes).ok()?))
}

fn encrypt_with(file: &Path, data: &[u8]) -> Option<Vec<u8>> {
    let nonce = random::<NONCE_LEN>()?;
    let mut sealed = data.to_vec();
    key(file, true)?.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut sealed).ok()?;
    Some([&nonce[..], &sealed].concat())
}

fn decrypt_with(file: &Path, data: &[u8]) -> Option<Vec<u8>> {
    let (nonce, sealed) = data.split_first_chunk::<NONCE_LEN>()?;
    let mut sealed = sealed.to_vec();
    let clear =
        key(file, false)?.open_in_place(Nonce::assume_unique_for_key(*nonce), Aad::empty(), &mut sealed).ok()?;
    Some(clear.to_vec())
}

pub fn encrypt(data: &[u8]) -> Option<Vec<u8>> {
    encrypt_with(&key_file()?, data)
}

/// None when it was changed, or encrypted with another key.
pub fn decrypt(data: &[u8]) -> Option<Vec<u8>> {
    decrypt_with(&key_file()?, data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn only_its_own_key_opens_a_secret() {
        let dir = std::env::temp_dir().join(format!("lazypoe2-secret-test-{}", std::process::id()));
        let (mine, other) = (dir.join("mine/key"), dir.join("other/key"));
        assert_eq!(decrypt_with(&mine, &[0; 64]), None);
        assert!(!mine.exists(), "reading makes no key");

        let sealed = encrypt_with(&mine, b"synthetic").unwrap();
        assert_eq!(std::fs::metadata(&mine).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(decrypt_with(&mine, &sealed).as_deref(), Some(&b"synthetic"[..]));
        assert_ne!(encrypt_with(&mine, b"synthetic").unwrap(), sealed);

        encrypt_with(&other, b"x").unwrap();
        assert_eq!(decrypt_with(&other, &sealed), None);
        let mut changed = sealed.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert_eq!(decrypt_with(&mine, &changed), None);
        assert_eq!(decrypt_with(&mine, b"short"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
