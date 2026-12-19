//! Lists font families installed on this machine for the appearance settings.

use crate::models::SystemFont;

#[cfg(windows)]
pub fn list_system_fonts() -> Vec<SystemFont> {
    use std::collections::BTreeMap;

    use windows_sys::Win32::Foundation::LPARAM;
    use windows_sys::Win32::Graphics::Gdi::{
        EnumFontFamiliesExW, GetDC, ReleaseDC, DEFAULT_CHARSET, FIXED_PITCH, LOGFONTW,
        SYMBOL_CHARSET, TEXTMETRICW,
    };

    type Families = BTreeMap<String, bool>;

    unsafe extern "system" fn collect(
        font: *const LOGFONTW,
        _metrics: *const TEXTMETRICW,
        _font_type: u32,
        out: LPARAM,
    ) -> i32 {
        // SAFETY: GDI passes a valid LOGFONTW, and `out` is the map handed to the enumeration below.
        let (font, families) = unsafe { (&*font, &mut *(out as *mut Families)) };
        let len = font
            .lfFaceName
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(font.lfFaceName.len());
        let name = String::from_utf16_lossy(&font.lfFaceName[..len]);
        // '@' marks the rotated variant of a font for vertical text.
        if !name.is_empty() && !name.starts_with('@') && font.lfCharSet != SYMBOL_CHARSET {
            let monospace = font.lfPitchAndFamily & 0b11 == FIXED_PITCH;
            *families.entry(name).or_insert(false) |= monospace;
        }
        1
    }

    let mut families = Families::new();
    // SAFETY: the DC is checked and released; the callback only runs during the call,
    // while `families` is alive and not otherwise borrowed.
    unsafe {
        let dc = GetDC(std::ptr::null_mut());
        if dc.is_null() {
            return Vec::new();
        }
        let mut filter: LOGFONTW = std::mem::zeroed();
        filter.lfCharSet = DEFAULT_CHARSET;
        EnumFontFamiliesExW(
            dc,
            &filter,
            Some(collect),
            &mut families as *mut Families as LPARAM,
            0,
        );
        ReleaseDC(std::ptr::null_mut(), dc);
    }
    families
        .into_iter()
        .map(|(family, monospace)| SystemFont { family, monospace })
        .collect()
}

#[cfg(target_os = "macos")]
pub fn list_system_fonts() -> Vec<SystemFont> {
    use std::collections::BTreeMap;
    use std::ffi::{c_char, c_void, CStr};

    type CFTypeRef = *const c_void;
    type CFArrayRef = *const c_void;
    type CFDictionaryRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFNumberRef = *const c_void;
    type CTFontCollectionRef = *const c_void;
    type CTFontDescriptorRef = *const c_void;
    type CFIndex = isize;

    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    const K_CF_NUMBER_SINT64_TYPE: CFIndex = 4;
    const K_CT_FONT_TRAIT_MONO_SPACE: u32 = 1 << 10;
    const K_CT_FONT_CLASS_MASK: u32 = 15 << 28;
    const K_CT_FONT_CLASS_SYMBOLIC: u32 = 12 << 28;

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: CFTypeRef);
        fn CFArrayGetCount(the_array: CFArrayRef) -> CFIndex;
        fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: CFIndex) -> *const c_void;
        fn CFDictionaryGetValue(the_dict: CFDictionaryRef, key: *const c_void) -> *const c_void;
        fn CFNumberGetValue(number: CFNumberRef, the_type: CFIndex, value_ptr: *mut c_void)
            -> bool;
        fn CFStringGetLength(the_string: CFStringRef) -> CFIndex;
        fn CFStringGetMaximumSizeForEncoding(length: CFIndex, encoding: u32) -> CFIndex;
        fn CFStringGetCString(
            the_string: CFStringRef,
            buffer: *mut c_char,
            buffer_size: CFIndex,
            encoding: u32,
        ) -> bool;
    }

    #[link(name = "CoreText", kind = "framework")]
    extern "C" {
        static kCTFontFamilyNameAttribute: CFStringRef;
        static kCTFontTraitsAttribute: CFStringRef;
        static kCTFontSymbolicTrait: CFStringRef;

        fn CTFontCollectionCreateFromAvailableFonts(
            options: CFDictionaryRef,
        ) -> CTFontCollectionRef;
        fn CTFontCollectionCreateMatchingFontDescriptors(
            collection: CTFontCollectionRef,
        ) -> CFArrayRef;
        fn CTFontDescriptorCopyAttribute(
            descriptor: CTFontDescriptorRef,
            attribute: CFStringRef,
        ) -> CFTypeRef;
    }

    unsafe fn cf_string_to_rust(s: CFStringRef) -> Option<String> {
        if s.is_null() {
            return None;
        }
        let len = CFStringGetLength(s);
        let max_bytes = CFStringGetMaximumSizeForEncoding(len, K_CF_STRING_ENCODING_UTF8) + 1;
        if max_bytes <= 1 {
            return None;
        }
        let mut buf = vec![0u8; max_bytes as usize];
        if CFStringGetCString(
            s,
            buf.as_mut_ptr() as *mut c_char,
            max_bytes,
            K_CF_STRING_ENCODING_UTF8,
        ) {
            CStr::from_bytes_until_nul(&buf)
                .ok()
                .map(|c| c.to_string_lossy().into_owned())
        } else {
            None
        }
    }

    let mut families: BTreeMap<String, bool> = BTreeMap::new();
    unsafe {
        let collection = CTFontCollectionCreateFromAvailableFonts(std::ptr::null());
        if collection.is_null() {
            return Vec::new();
        }
        let descriptors = CTFontCollectionCreateMatchingFontDescriptors(collection);
        if !descriptors.is_null() {
            let count = CFArrayGetCount(descriptors);
            for i in 0..count {
                let desc = CFArrayGetValueAtIndex(descriptors, i) as CTFontDescriptorRef;
                if desc.is_null() {
                    continue;
                }
                let family_cf = CTFontDescriptorCopyAttribute(desc, kCTFontFamilyNameAttribute);
                let family = cf_string_to_rust(family_cf);
                if !family_cf.is_null() {
                    CFRelease(family_cf);
                }
                let Some(name) = family else { continue };
                // Leading '.' marks private macOS UI/fallback fonts (e.g. ".SF NS", ".LastResort").
                if name.is_empty() || name.starts_with('.') {
                    continue;
                }

                let mut symbolic: u32 = 0;
                let traits_cf = CTFontDescriptorCopyAttribute(desc, kCTFontTraitsAttribute);
                if !traits_cf.is_null() {
                    let sym_num = CFDictionaryGetValue(traits_cf, kCTFontSymbolicTrait);
                    if !sym_num.is_null() {
                        let mut val: i64 = 0;
                        if CFNumberGetValue(
                            sym_num,
                            K_CF_NUMBER_SINT64_TYPE,
                            &mut val as *mut i64 as *mut c_void,
                        ) {
                            symbolic = val as u32;
                        }
                    }
                    CFRelease(traits_cf);
                }
                if (symbolic & K_CT_FONT_CLASS_MASK) == K_CT_FONT_CLASS_SYMBOLIC {
                    continue;
                }
                let monospace = (symbolic & K_CT_FONT_TRAIT_MONO_SPACE) != 0;
                *families.entry(name).or_insert(false) |= monospace;
            }
            CFRelease(descriptors);
        }
        CFRelease(collection);
    }

    families
        .into_iter()
        .map(|(family, monospace)| SystemFont { family, monospace })
        .collect()
}

/// Other platforms keep the bundled fonts only.
#[cfg(all(not(windows), not(target_os = "macos")))]
pub fn list_system_fonts() -> Vec<SystemFont> {
    Vec::new()
}

#[cfg(all(test, windows))]
mod tests {
    use super::list_system_fonts;

    #[test]
    fn lists_installed_families_and_flags_monospace() {
        let fonts = list_system_fonts();
        let find = |name: &str| fonts.iter().find(|f| f.family == name);
        assert!(
            find("Consolas")
                .expect("Consolas ships with Windows")
                .monospace
        );
        assert!(
            !find("Segoe UI")
                .expect("Segoe UI ships with Windows")
                .monospace
        );
        assert!(fonts.iter().all(|f| !f.family.starts_with('@')));
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::list_system_fonts;

    #[test]
    fn lists_installed_families_and_flags_monospace() {
        let fonts = list_system_fonts();
        let find = |name: &str| fonts.iter().find(|f| f.family == name);
        assert!(find("Menlo").expect("Menlo ships with macOS").monospace);
        assert!(
            !find("Helvetica")
                .expect("Helvetica ships with macOS")
                .monospace
        );
        assert!(fonts.iter().all(|f| !f.family.starts_with('.')));
    }
}
