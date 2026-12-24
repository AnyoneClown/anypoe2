//! The sum that tells whether a file is the right one. Windows works it out.

use std::ptr::null_mut;
use windows_sys::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};

/// In hexadecimal digits. `None` only if Windows cannot do it.
pub(super) fn sha256(bytes: &[u8]) -> Option<String> {
    let mut sum = [0u8; 32];
    let length = u32::try_from(bytes.len()).ok()?;
    // SAFETY: both pointers come with the length of what they point to.
    let status = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, null_mut(), 0, bytes.as_ptr(), length, sum.as_mut_ptr(), 32) };
    (status == 0).then(|| sum.iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sums_are_those_everybody_gets() {
        assert_eq!(sha256(b"").unwrap(), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
