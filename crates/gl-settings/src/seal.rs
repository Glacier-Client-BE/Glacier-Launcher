//! Sign-in tokens and keys on disk are encrypted by Windows (DPAPI) for this
//! Windows user, so a copied `settings.json` signs nobody in.

const PREFIX: &str = "dpapi:";

/// Encrypts `text`, or gives it back as it is when Windows can't: a readable
/// token is better than a lost one.
pub fn seal(text: &str) -> String {
    if text.is_empty() || text.starts_with(PREFIX) {
        return text.to_string();
    }
    match crypt(text.as_bytes(), true) {
        Some(bytes) => {
            let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            format!("{PREFIX}{hex}")
        }
        None => text.to_string(),
    }
}

/// The text behind `sealed`. Empty when it was sealed for another Windows user
/// or PC, which reads as signed out. What was never sealed stays as it is.
pub fn open(sealed: &str) -> String {
    let Some(hex) = sealed.strip_prefix(PREFIX) else {
        return sealed.to_string();
    };
    let bytes: Option<Vec<u8>> = (hex.len().is_multiple_of(2) && hex.is_ascii())
        .then(|| {
            (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
                .collect()
        })
        .flatten();
    bytes
        .and_then(|b| crypt(&b, false))
        .and_then(|b| String::from_utf8(b).ok())
        .unwrap_or_default()
}

/// True for a value that still lies on disk in the open.
pub fn is_open(text: &str) -> bool {
    cfg!(windows) && !text.is_empty() && !text.starts_with(PREFIX)
}

#[cfg(windows)]
fn crypt(input: &[u8], protect: bool) -> Option<Vec<u8>> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let from = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(input.len()).ok()?,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut to = CRYPT_INTEGER_BLOB::default();
    // SAFETY: `from` points at `input`, which outlives the call and is only
    // read. Windows allocates `to`; it is copied and then freed once.
    unsafe {
        if protect {
            let flags = CRYPTPROTECT_UI_FORBIDDEN;
            CryptProtectData(&from, PCWSTR::null(), None, None, None, flags, &mut to).ok()?;
        } else {
            let flags = CRYPTPROTECT_UI_FORBIDDEN;
            CryptUnprotectData(&from, None, None, None, None, flags, &mut to).ok()?;
        }
        let out = if to.pbData.is_null() {
            Vec::new()
        } else {
            std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec()
        };
        LocalFree(Some(HLOCAL(to.pbData.cast())));
        Some(out)
    }
}

#[cfg(not(windows))]
fn crypt(_: &[u8], _: bool) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_text_comes_back_and_damaged_text_reads_as_signed_out() {
        assert_eq!(open("plain"), "plain");
        assert_eq!((seal("").as_str(), open("").as_str()), ("", ""));
        for bad in ["dpapi:", "dpapi:zz", "dpapi:abc", "dpapi:00ff", "dpapi:é1"] {
            assert_eq!(open(bad), "", "{bad}");
        }
        let sealed = seal("tökén");
        if cfg!(windows) {
            assert!(sealed.starts_with(PREFIX) && !sealed.contains("tök"));
        }
        assert_eq!(seal(&sealed), sealed);
        assert_eq!(open(&sealed), "tökén");
    }
}
