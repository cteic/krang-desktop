//! API keys in the macOS Keychain: one generic password per agent, under
//! one service name. The key is the item's secret data. Its last four
//! characters are the item's comment, so Settings can say which key is
//! saved without reading the key itself.
//!
//! Only this file talks to the Keychain, through the Security framework.
//! It never runs the `security` command, which would put the key in a
//! process list.

use crate::chat::billing::Secret;

/// The service every key is saved under.
pub const SERVICE: &str = "ie.cteic.krang-desktop.api-key";

/// Names another service, for pictures and tests, so they never touch the
/// person's own keys.
pub const ENV_SERVICE: &str = "KRANG_KEYCHAIN_SERVICE";

pub fn service() -> String {
    // Tests never read or write the person's own keys.
    if cfg!(test) {
        return String::from("ie.cteic.krang-desktop.test-only");
    }
    std::env::var(ENV_SERVICE)
        .ok()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| String::from(SERVICE))
}

#[cfg(target_os = "macos")]
mod mac {
    use core_foundation::base::{CFType, CFTypeRef, OSStatus, TCFType};
    use core_foundation::boolean::CFBoolean;
    use core_foundation::data::CFData;
    use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
    use core_foundation::string::{CFString, CFStringRef};

    use crate::chat::billing::Secret;

    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        static kSecClass: CFStringRef;
        static kSecClassGenericPassword: CFStringRef;
        static kSecAttrService: CFStringRef;
        static kSecAttrAccount: CFStringRef;
        static kSecAttrLabel: CFStringRef;
        static kSecAttrComment: CFStringRef;
        static kSecValueData: CFStringRef;
        static kSecReturnData: CFStringRef;
        static kSecReturnAttributes: CFStringRef;
        static kSecMatchLimit: CFStringRef;
        static kSecMatchLimitOne: CFStringRef;
        fn SecItemAdd(attributes: CFDictionaryRef, result: *mut CFTypeRef) -> OSStatus;
        fn SecItemCopyMatching(query: CFDictionaryRef, result: *mut CFTypeRef) -> OSStatus;
        fn SecItemDelete(query: CFDictionaryRef) -> OSStatus;
    }

    const NOT_FOUND: OSStatus = -25300;

    fn name(constant: CFStringRef) -> CFString {
        // SAFETY: the constant is a static string the framework owns.
        unsafe { CFString::wrap_under_get_rule(constant) }
    }

    fn word(text: &str) -> CFType {
        CFString::new(text).as_CFType()
    }

    /// The fields that pick out one agent's item.
    fn item(service: &str, account: &str) -> Vec<(CFString, CFType)> {
        // SAFETY: reading framework constants, which never change.
        unsafe {
            vec![
                (name(kSecClass), name(kSecClassGenericPassword).as_CFType()),
                (name(kSecAttrService), word(service)),
                (name(kSecAttrAccount), word(account)),
            ]
        }
    }

    fn failed(status: OSStatus) -> String {
        format!("the Keychain said no (code {status})")
    }

    pub fn save(service: &str, account: &str, key: &Secret) -> Result<(), String> {
        delete(service, account)?;
        let mut fields = item(service, account);
        // SAFETY: as in `item`.
        unsafe {
            fields.push((
                name(kSecValueData),
                CFData::from_buffer(key.expose().as_bytes()).as_CFType(),
            ));
            fields.push((name(kSecAttrComment), word(&key.ending())));
            fields.push((
                name(kSecAttrLabel),
                word(&format!("Krang Desktop API key: {account}")),
            ));
        }
        let query = CFDictionary::from_CFType_pairs(&fields);
        // SAFETY: the dictionary lives across the call; no result is asked for.
        let status = unsafe { SecItemAdd(query.as_concrete_TypeRef(), std::ptr::null_mut()) };
        match status {
            0 => Ok(()),
            status => Err(failed(status)),
        }
    }

    /// Asks for one item, returning what the extra fields ask for.
    fn copy(service: &str, account: &str, ask: CFStringRef) -> Result<Option<CFType>, String> {
        let mut fields = item(service, account);
        // SAFETY: as in `item`.
        unsafe {
            fields.push((name(ask), CFBoolean::true_value().as_CFType()));
            fields.push((name(kSecMatchLimit), name(kSecMatchLimitOne).as_CFType()));
        }
        let query = CFDictionary::from_CFType_pairs(&fields);
        let mut result: CFTypeRef = std::ptr::null();
        // SAFETY: `result` is written only on success, with an owned reference.
        let status = unsafe { SecItemCopyMatching(query.as_concrete_TypeRef(), &mut result) };
        match status {
            0 if !result.is_null() => {
                // SAFETY: the framework hands over a reference we now own.
                Ok(Some(unsafe { CFType::wrap_under_create_rule(result) }))
            }
            0 | NOT_FOUND => Ok(None),
            status => Err(failed(status)),
        }
    }

    pub fn load(service: &str, account: &str) -> Result<Option<Secret>, String> {
        // SAFETY: reading a framework constant.
        let Some(found) = copy(service, account, unsafe { kSecReturnData })? else {
            return Ok(None);
        };
        let data: Option<CFData> = found.downcast_into();
        let data = data.ok_or_else(|| String::from("the Keychain item is not a key"))?;
        let text = std::str::from_utf8(data.bytes())
            .map_err(|_| String::from("the saved key is not text"))?;
        Ok(Secret::new(text))
    }

    pub fn ending(service: &str, account: &str) -> Result<Option<String>, String> {
        // SAFETY: reading a framework constant.
        let Some(found) = copy(service, account, unsafe { kSecReturnAttributes })? else {
            return Ok(None);
        };
        let attributes: Option<CFDictionary> = found.downcast_into();
        let comment = attributes.and_then(|attributes| {
            // SAFETY: a framework constant as the key.
            let key = unsafe { kSecAttrComment };
            let value = attributes.find(key.cast())?;
            // SAFETY: the value is a CF object the dictionary holds.
            let value = unsafe { CFType::wrap_under_get_rule(*value) };
            value
                .downcast_into::<CFString>()
                .map(|text| text.to_string())
        });
        Ok(Some(comment.unwrap_or_default()))
    }

    pub fn delete(service: &str, account: &str) -> Result<(), String> {
        let query = CFDictionary::from_CFType_pairs(&item(service, account));
        // SAFETY: the dictionary lives across the call.
        match unsafe { SecItemDelete(query.as_concrete_TypeRef()) } {
            0 | NOT_FOUND => Ok(()),
            status => Err(failed(status)),
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod mac {
    use crate::chat::billing::Secret;

    const NONE: &str = "API keys are kept in the macOS Keychain, which this system does not have";

    pub fn save(_: &str, _: &str, _: &Secret) -> Result<(), String> {
        Err(String::from(NONE))
    }

    pub fn load(_: &str, _: &str) -> Result<Option<Secret>, String> {
        Ok(None)
    }

    pub fn ending(_: &str, _: &str) -> Result<Option<String>, String> {
        Ok(None)
    }

    pub fn delete(_: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
}

/// Saves an agent's key, replacing any key saved before.
pub fn save(service: &str, account: &str, key: &Secret) -> Result<(), String> {
    mac::save(service, account, key)
}

/// The saved key, to start a run with. May show a Keychain prompt.
pub fn load(service: &str, account: &str) -> Result<Option<Secret>, String> {
    mac::load(service, account)
}

/// The last four characters of the saved key, without reading the key.
/// None when no key is saved.
pub fn ending(service: &str, account: &str) -> Result<Option<String>, String> {
    mac::ending(service, account)
}

/// Removes an agent's key. Removing a key that is not there is fine.
pub fn delete(service: &str, account: &str) -> Result<(), String> {
    mac::delete(service, account)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    /// A service only this test uses, removed at the end.
    const TEST_SERVICE: &str = "ie.cteic.krang-desktop.test-only";

    /// Writes to the login Keychain, which may ask for a password on a
    /// Mac where no one is there to answer: so it runs only when asked,
    /// with `cargo test -- --ignored keychain`.
    #[test]
    #[ignore = "uses the login Keychain, which may show a prompt"]
    fn keychain_saves_replaces_and_deletes_a_made_up_key() {
        let account = format!("claude-{}", std::process::id());
        let first = Secret::new("sk-test-0000-first-made-up").unwrap();
        let second = Secret::new("sk-test-0000-second-made-up-9876").unwrap();
        let _ = delete(TEST_SERVICE, &account);
        assert_eq!(ending(TEST_SERVICE, &account), Ok(None));
        assert_eq!(load(TEST_SERVICE, &account), Ok(None));
        assert_eq!(save(TEST_SERVICE, &account, &first), Ok(()));
        assert_eq!(load(TEST_SERVICE, &account), Ok(Some(first)));
        assert_eq!(save(TEST_SERVICE, &account, &second), Ok(()));
        assert_eq!(
            ending(TEST_SERVICE, &account).unwrap().as_deref(),
            Some("9876")
        );
        assert_eq!(load(TEST_SERVICE, &account), Ok(Some(second)));
        assert_eq!(delete(TEST_SERVICE, &account), Ok(()));
        assert_eq!(delete(TEST_SERVICE, &account), Ok(()));
        assert_eq!(load(TEST_SERVICE, &account), Ok(None));
    }

    #[test]
    fn the_service_can_be_named_for_pictures() {
        assert_eq!(SERVICE, "ie.cteic.krang-desktop.api-key");
        assert_ne!(TEST_SERVICE, SERVICE);
    }
}
