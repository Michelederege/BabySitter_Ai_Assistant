//! History, facts and secrets, encrypted with Windows' own protection (DPAPI).
//! Byte-compatible with the Python version: MAGIC then the DPAPI blob.

use std::path::Path;

pub const MAGIC: &[u8] = b"BSDPAPI1\n";
const DESCRIPTION: &str = "BabySitter history and facts";

#[cfg(windows)]
pub fn protect_blob(data: &[u8], description: &str) -> std::io::Result<Vec<u8>> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptProtectData, CRYPT_INTEGER_BLOB};
    let wide: Vec<u16> = description.encode_utf16().chain(std::iter::once(0)).collect();
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(&input, PCWSTR(wide.as_ptr()), None, None, None, 0, &mut out)
            .map_err(|_| std::io::Error::other("Windows DPAPI refused the key."))?;
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(HLOCAL(out.pbData as _));
        Ok(bytes)
    }
}

#[cfg(windows)]
pub fn unprotect_blob(data: &[u8]) -> std::io::Result<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(&input, None, None, None, None, 0, &mut out)
            .map_err(|_| std::io::Error::other("This file was encrypted by another Windows user or PC."))?;
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(HLOCAL(out.pbData as _));
        Ok(bytes)
    }
}

#[cfg(not(windows))]
pub fn protect_blob(data: &[u8], _d: &str) -> std::io::Result<Vec<u8>> { Ok(data.to_vec()) }
#[cfg(not(windows))]
pub fn unprotect_blob(data: &[u8]) -> std::io::Result<Vec<u8>> { Ok(data.to_vec()) }

pub fn is_sealed(data: &[u8]) -> bool { data.starts_with(MAGIC) }

pub fn seal(text: &str) -> std::io::Result<Vec<u8>> {
    if !cfg!(windows) { return Ok(text.as_bytes().to_vec()); }
    let mut out = MAGIC.to_vec();
    out.extend(protect_blob(text.as_bytes(), DESCRIPTION)?);
    Ok(out)
}

pub fn unseal(data: &[u8]) -> std::io::Result<String> {
    let raw = if is_sealed(data) { unprotect_blob(&data[MAGIC.len()..])? } else { data.to_vec() };
    String::from_utf8(raw).map_err(|_| std::io::Error::other("The file is not text."))
}

pub fn read_private(path: &Path) -> std::io::Result<String> { unseal(&std::fs::read(path)?) }

pub fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
    let tmp = path.with_file_name(format!("{}.tmp", path.file_name().unwrap_or_default().to_string_lossy()));
    std::fs::write(&tmp, seal(text)?)?;
    crate::paths::replace_with_retry(&tmp, path)
}

/// Encrypt plain files left by an older version. Returns how many were sealed.
pub fn seal_existing(paths: &[std::path::PathBuf]) -> usize {
    let mut n = 0;
    for p in paths {
        let Ok(data) = std::fs::read(p) else { continue };
        if data.is_empty() || is_sealed(&data) { continue; }
        let Ok(text) = String::from_utf8(data) else { continue };
        if write_private(p, &text).is_ok() { n += 1; }
    }
    n
}

/// A secret (token, key) saved alone in a .dpapi file, with no MAGIC header.
pub fn save_secret(path: &Path, value: &str, description: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
    let blob = protect_blob(value.as_bytes(), description)?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, blob)?;
    crate::paths::replace_with_retry(&tmp, path)
}

pub fn load_secret(path: &Path) -> Option<String> {
    let data = std::fs::read(path).ok()?;
    let raw = unprotect_blob(&data).ok()?;
    String::from_utf8(raw).ok()
}
