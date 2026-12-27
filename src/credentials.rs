//! Keys never enter Config or a Markdown export. Scope each credential to the complete URL.
#[cfg(windows)]
mod windows {
    use windows_sys::Win32::Security::Credentials::*;
    fn target(url: &str) -> Vec<u16> {
        format!("Anchor/API/{url}")
            .encode_utf16()
            .chain([0])
            .collect()
    }
    pub fn read(url: &str) -> Option<String> {
        let name = target(url);
        let mut ptr = std::ptr::null_mut();
        // SAFETY: the NUL-terminated name lives through the call. Windows owns the
        // returned buffer, which is copied before freeing it exactly once.
        unsafe {
            if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) == 0 {
                return None;
            }
            let c = &*ptr;
            let result = if c.CredentialBlob.is_null() {
                None
            } else {
                String::from_utf8(
                    std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize)
                        .to_vec(),
                )
                .ok()
            };
            CredFree(ptr.cast());
            result
        }
    }
    pub fn write(url: &str, key: &str) -> Result<(), String> {
        if key.is_empty() || key.len() > 2500 {
            return Err("密钥长度不符合要求".into());
        }
        let mut name = target(url);
        let mut data = key.as_bytes().to_vec();
        let c = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: name.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            CredentialBlob: data.as_mut_ptr(),
            CredentialBlobSize: data.len() as u32,
            ..Default::default()
        };
        // SAFETY: the borrowed buffers remain live for this synchronous API.
        if unsafe { CredWriteW(&c, 0) } == 0 {
            Err("无法写入 Windows 凭据管理器".into())
        } else {
            Ok(())
        }
    }
    pub fn remove(url: &str) -> Result<(), String> {
        // SAFETY: target produces a live, NUL-terminated UTF-16 string.
        if unsafe { CredDeleteW(target(url).as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
            Err("没有可删除的密钥，或凭据管理器不可用".into())
        } else {
            Ok(())
        }
    }
}
#[cfg(windows)]
pub use windows::*;
#[cfg(not(windows))]
pub fn read(_: &str) -> Option<String> {
    None
}
#[cfg(not(windows))]
pub fn write(_: &str, _: &str) -> Result<(), String> {
    Err("此平台请使用供应商环境变量".into())
}
#[cfg(not(windows))]
pub fn remove(_: &str) -> Result<(), String> {
    Err("此平台请在环境变量中删除".into())
}
#[cfg(all(windows, test))]
#[test]
#[ignore = "requires explicit permission to write a temporary system credential"]
fn credential_isolation() {
    let target = format!("https://test.invalid/{}", std::process::id());
    write(&target, "test-only").unwrap();
    assert_eq!(read(&target).as_deref(), Some("test-only"));
    assert!(read(&(target.clone() + "/other")).is_none());
    remove(&target).unwrap();
    assert!(read(&target).is_none());
}
