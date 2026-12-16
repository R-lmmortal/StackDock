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

/// Other platforms keep the bundled fonts only.
#[cfg(not(windows))]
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
