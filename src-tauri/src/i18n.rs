use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Locale {
    ZhCn = 0,
    En = 1,
}

static ACTIVE_LOCALE: AtomicU8 = AtomicU8::new(Locale::ZhCn as u8);

pub fn normalize_locale_setting(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "auto" | "system" => Some("auto"),
        "zh" | "zh-cn" | "zh_cn" | "zh-hans" => Some("zh-CN"),
        "en" | "en-us" | "en_us" | "en-gb" => Some("en"),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
fn detect_macos_preferred_locale() -> Option<Locale> {
    use std::ffi::{c_char, c_void, CStr};

    type CFTypeRef = *const c_void;
    type CFArrayRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFIndex = isize;
    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFLocaleCopyPreferredLanguages() -> CFArrayRef;
        fn CFArrayGetCount(the_array: CFArrayRef) -> CFIndex;
        fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: CFIndex) -> *const c_void;
        fn CFStringGetLength(the_string: CFStringRef) -> CFIndex;
        fn CFStringGetMaximumSizeForEncoding(length: CFIndex, encoding: u32) -> CFIndex;
        fn CFStringGetCString(
            the_string: CFStringRef,
            buffer: *mut c_char,
            buffer_size: CFIndex,
            encoding: u32,
        ) -> bool;
        fn CFRelease(cf: CFTypeRef);
    }

    unsafe {
        let langs = CFLocaleCopyPreferredLanguages();
        if langs.is_null() {
            return None;
        }
        let mut resolved = None;
        if CFArrayGetCount(langs) > 0 {
            let first = CFArrayGetValueAtIndex(langs, 0) as CFStringRef;
            if !first.is_null() {
                let len = CFStringGetLength(first);
                let max_bytes =
                    CFStringGetMaximumSizeForEncoding(len, K_CF_STRING_ENCODING_UTF8) + 1;
                if max_bytes > 1 {
                    let mut buf = vec![0u8; max_bytes as usize];
                    if CFStringGetCString(
                        first,
                        buf.as_mut_ptr() as *mut c_char,
                        max_bytes,
                        K_CF_STRING_ENCODING_UTF8,
                    ) {
                        if let Ok(s) = CStr::from_bytes_until_nul(&buf) {
                            let lower = s.to_string_lossy().to_ascii_lowercase();
                            resolved = Some(if lower.starts_with("zh") {
                                Locale::ZhCn
                            } else {
                                Locale::En
                            });
                        }
                    }
                }
            }
        }
        CFRelease(langs);
        resolved
    }
}

pub fn detect_system_locale() -> Locale {
    #[cfg(windows)]
    {
        // Primary language ID occupies the low 10 bits; 0x04 is LANG_CHINESE.
        let lang_id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        if (lang_id & 0x03FF) == 0x04 {
            Locale::ZhCn
        } else {
            Locale::En
        }
    }

    #[cfg(not(windows))]
    {
        for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(val) = std::env::var(key) {
                let lower = val.trim().to_ascii_lowercase();
                if lower.is_empty() || lower == "c" || lower == "posix" {
                    continue;
                }
                return if lower.starts_with("zh") {
                    Locale::ZhCn
                } else {
                    Locale::En
                };
            }
        }
        #[cfg(target_os = "macos")]
        if let Some(locale) = detect_macos_preferred_locale() {
            return locale;
        }
        Locale::En
    }
}

pub fn resolve_locale(setting: &str) -> Locale {
    match normalize_locale_setting(setting) {
        Some("en") => Locale::En,
        Some("zh-CN") => Locale::ZhCn,
        _ => detect_system_locale(),
    }
}

pub fn set_locale_setting(setting: &str) -> Locale {
    let resolved = resolve_locale(setting);
    ACTIVE_LOCALE.store(resolved as u8, Ordering::Release);
    resolved
}

pub fn current_locale() -> Locale {
    match ACTIVE_LOCALE.load(Ordering::Acquire) {
        1 => Locale::En,
        _ => Locale::ZhCn,
    }
}

#[inline]
pub fn is_en() -> bool {
    current_locale() == Locale::En
}

#[inline]
pub fn tr_for<'a>(locale: Locale, zh: &'a str, en: &'a str) -> &'a str {
    match locale {
        Locale::ZhCn => zh,
        Locale::En => en,
    }
}

#[inline]
pub fn tr<'a>(zh: &'a str, en: &'a str) -> &'a str {
    tr_for(current_locale(), zh, en)
}

#[macro_export]
macro_rules! tf {
    ($zh:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::is_en() {
            format!($en $(, $arg)*)
        } else {
            format!($zh $(, $arg)*)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_resolves_explicit_locales() {
        assert_eq!(normalize_locale_setting("auto"), Some("auto"));
        assert_eq!(normalize_locale_setting("zh-cn"), Some("zh-CN"));
        assert_eq!(normalize_locale_setting("EN"), Some("en"));
        assert_eq!(normalize_locale_setting("fr-FR"), None);

        assert_eq!(resolve_locale("zh-CN"), Locale::ZhCn);
        assert_eq!(resolve_locale("en"), Locale::En);
        assert_eq!(
            tr_for(Locale::ZhCn, "打开主窗口", "Show StackDock"),
            "打开主窗口"
        );
        assert_eq!(
            tr_for(Locale::En, "打开主窗口", "Show StackDock"),
            "Show StackDock"
        );
    }
}
