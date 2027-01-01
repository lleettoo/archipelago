use super::*;
use windows_sys::Win32::System::Registry::*;
pub unsafe fn light() -> bool {
    let key = w("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    for name in ["AppsUseLightTheme", "SystemUsesLightTheme"] {
        let mut value = 0u32;
        let mut size = 4;
        if RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            w(name).as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut value as *mut u32).cast(),
            &mut size,
        ) == 0
        {
            return value != 0;
        }
    }
    false
}
pub unsafe fn update() {
    let current = light();
    let changed = S.with_borrow_mut(|s| {
        if s.light == current {
            return None;
        }
        s.light = current;
        Some(s.wins)
    });
    if let Some(wins) = changed {
        manager::refresh_if_open();
        for h in wins {
            if !h.is_null() {
                InvalidateRect(h, null(), 0);
            }
        }
    }
}
