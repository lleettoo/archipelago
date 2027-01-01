use super::*;
use windows_sys::Win32::UI::Controls::{
    InitCommonControlsEx, ICC_BAR_CLASSES, INITCOMMONCONTROLSEX, TBM_SETPOS, TBM_SETRANGEMAX,
    TBS_NOTICKS,
};
pub type Style = [u8;4];
pub type Styles = [Style;COUNT];
pub const DEFAULT:Style = [0,3,50,50];
pub const LIMIT:Style = [95,24,100,100];
pub fn load() -> Styles {
    fs::read(dir().join("appearance"))
        .ok()
        .and_then(|b| decode(&b))
        .unwrap_or([DEFAULT; COUNT])
}
fn decode(b: &[u8]) -> Option<Styles> {
    let stride=if b.len()==COUNT*4{4}else if matches!(b.len(),6|15|18|21|24){3}else{return None;};
    if b.iter().enumerate().any(|(i,x)|*x>LIMIT[i%stride]){return None;}
    let mut result = [DEFAULT; COUNT];
    for (v, bytes) in result.iter_mut().zip(b.chunks_exact(stride)) {
        v[..stride].copy_from_slice(bytes)
    }
    if b.len() == 15 {
        result[5] = result[4];
    }
    if b.len() < 21 { result[6]=result[2]; }
    Some(result)
}
pub unsafe fn register() {
    let init = INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as _,
        dwICC: ICC_BAR_CLASSES,
    };
    InitCommonControlsEx(&init);
    let cls = w("Dao.Appearance");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(panel),
        lpszClassName: cls.as_ptr(),
        hInstance: GetModuleHandleW(null()),
        hbrBackground: (COLOR_BTNFACE + 1) as _,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        ..std::mem::zeroed()
    };
    RegisterClassW(&wc);
    S.with_borrow_mut(|s| s.styles = load());
}
pub unsafe fn open(owner: HWND) {
    let (old, i) = S.with_borrow(|s| (s.panel, s.index(owner)));
    if !old.is_null() {
        if S.with_borrow(|s| s.target) == i {
            SetForegroundWindow(old);
            return;
        }
        SendMessageW(old, WM_CLOSE, 0, 0);
    }
    S.with_borrow_mut(|s| {
        s.target = i;
        s.before = s.styles;
    });
    let mut r = std::mem::zeroed();
    GetWindowRect(owner, &mut r);
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as _,
        ..std::mem::zeroed()
    };
    GetMonitorInfoW(
        MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST),
        &mut info,
    );
    let area = info.rcWork;
    let dpi = GetDpiForWindow(owner);
    let scale = |x: i32| x * dpi as i32 / 96;
    let style = WS_CAPTION | WS_SYSMENU;
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: scale(332),
        bottom: scale(382),
    };
    AdjustWindowRectExForDpi(&mut rect, style, 0, WS_EX_TOOLWINDOW, dpi);
    let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
    let x = if r.right + width <= area.right {
        r.right
    } else {
        r.left - width
    };
    let h = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        w("Dao.Appearance").as_ptr(),
        w(&format!("{}　外觀設定", TITLES[i])).as_ptr(),
        style,
        x.min(area.right - width).max(area.left),
        r.top.max(area.top).min(area.bottom - height),
        width,
        height,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    if !h.is_null() {
        S.with_borrow_mut(|s| s.panel = h);
        ShowWindow(h, SW_SHOW);
        SetForegroundWindow(h);
        SetFocus(GetDlgItem(h, 10));
    }
}
unsafe fn set(h: HWND, values: Style) {
    for (i, v) in values.iter().enumerate() {
        SendMessageW(GetDlgItem(h, 10 + i as i32), TBM_SETPOS, 1, *v as _);
    }
    preview(h);
}
fn global_style(mut styles:Styles,channel:Option<usize>,values:Style)->Styles{
    for style in &mut styles{if let Some(n)=channel{style[n]=values[n];}else{*style=values;}}
    styles
}
pub unsafe fn commit_all(channel:Option<usize>,values:Style)->bool{
    if channel.is_some_and(|n|n>=4)||values.iter().zip(LIMIT).any(|(v,max)|*v>max){return false;}
    let old=S.with_borrow(|s|s.styles);let styles=global_style(old,channel,values);
    if old==styles{return true;}if fs::write(dir().join("appearance"),styles.concat()).is_err(){return false;}apply(styles);true
}
#[test]
fn global_appearance_preserves_unedited_channels(){let mut old=[DEFAULT;COUNT];old[3]=[16,8,90,75];let next=global_style(old,Some(0),[25,0,0,0]);assert!(next.iter().all(|v|v[0]==25));assert_eq!(next[3],[25,8,90,75]);assert_eq!(next[0],[25,3,50,50]);let shaded=global_style(next,Some(3),[0,0,0,90]);assert_eq!(shaded[3],[25,8,90,90]);assert_eq!(global_style(shaded,None,DEFAULT),[DEFAULT;COUNT]);}
pub unsafe fn commit(i:usize,values:Style)->bool {
    if i>=COUNT||values.iter().zip(LIMIT).any(|(v,max)|*v>max){return false;}
    let mut styles=S.with_borrow(|s|s.styles);
    if styles[i]==values{return true;}
    styles[i]=values;
    if fs::write(dir().join("appearance"), styles.concat()).is_err(){return false;}
    apply(styles);
    true
}
unsafe fn apply(styles: Styles) {
    let (wins, old) = S.with_borrow_mut(|s| (s.wins, std::mem::replace(&mut s.styles, styles)));
    for i in 0..COUNT {
        if styles[i] != old[i] {
            InvalidateRect(wins[i], null(), 0);
        }
    }
}
unsafe fn preview(h: HWND) {
    let (mut styles, i) = S.with_borrow(|s| (s.before, s.target));
    for n in 0..4 {
        let v = SendMessageW(GetDlgItem(h, 10 + n), WM_USER, 0, 0) as u8; // TBM_GETPOS
        styles[i][n as usize] = v;
        let text = if n == 1 {
            format!("{v} / 24")
        } else {
            format!("{v}%")
        };
        SetWindowTextW(GetDlgItem(h, 20 + n), w(&text).as_ptr());
    }
    if SendMessageW(GetDlgItem(h, 30), BM_GETCHECK, 0, 0) == 1 {
        styles = [styles[i]; COUNT];
    }
    apply(styles);
}
unsafe extern "system" fn panel(h: HWND, m: u32, a: usize, b: isize) -> isize {
    match m {
        WM_CREATE => {
            let scale = |x: i32| x * GetDpiForWindow(h) as i32 / 96;
            let font = CreateFontW(
                -scale(15),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                w("Microsoft JhengHei UI").as_ptr(),
            );
            SetWindowLongPtrW(h, GWLP_USERDATA, font as _);
            let child = |id: i32, kind: &str, title: &str, x, y, width, height, style: u32| {
                let c = CreateWindowExW(
                    0,
                    w(kind).as_ptr(),
                    w(title).as_ptr(),
                    WS_CHILD | WS_VISIBLE | style,
                    scale(x),
                    scale(y),
                    scale(width),
                    scale(height),
                    h,
                    id as _,
                    GetModuleHandleW(null()),
                    null(),
                );
                SendMessageW(c, WM_SETFONT, font as _, 1);
                c
            };
            for n in 0..4 {
                let y = 18 + n * 66;
                child(
                    40 + n,
                    "STATIC",
                    ["掛件透明度", "背景模糊", "陰影強度", "底色深淺（深）"][n as usize],
                    20,
                    y,
                    198,
                    23,
                    0,
                );
                child(20 + n, "STATIC", "", 228, y, 84, 23, 2);
                let slider = child(
                    10 + n,
                    "msctls_trackbar32",
                    "",
                    14,
                    y + 23,
                    304,
                    30,
                    WS_TABSTOP | TBS_NOTICKS,
                );
                SendMessageW(slider, TBM_SETRANGEMAX, 1, LIMIT[n as usize] as _);
            }
            child(
                30,
                "BUTTON",
                "同步套用到所有掛件",
                20,
                282,
                290,
                26,
                WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            );
            child(31, "BUTTON", "還原預設", 18, 329, 96, 34, WS_TABSTOP);
            child(2, "BUTTON", "取消", 148, 329, 78, 34, WS_TABSTOP);
            child(
                1,
                "BUTTON",
                "儲存",
                235,
                329,
                78,
                34,
                WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
            );
            set(h, S.with_borrow(|s| s.styles[s.target]));
        }
        WM_HSCROLL => preview(h),
        WM_COMMAND => match a & 65535 {
            30 => preview(h),
            31 => set(h, DEFAULT),
            1 => {
                let data = S.with_borrow(|s| s.styles);
                if fs::write(dir().join("appearance"), data.concat()).is_err() {
                    MessageBoxW(
                        h,
                        w("無法儲存外觀設定，請檢查資料夾權限。").as_ptr(),
                        w("群島").as_ptr(),
                        MB_OK,
                    );
                    return 0;
                }
                S.with_borrow_mut(|s| s.before = data);
                DestroyWindow(h);
            }
            2 => {
                DestroyWindow(h);
            }
            _ => {}
        },
        WM_CLOSE => {
            DestroyWindow(h);
        }
        WM_DESTROY => {
            let before = S.with_borrow_mut(|s| {
                s.panel = null_mut();
                s.before
            });
            apply(before);
            DeleteObject(GetWindowLongPtrW(h, GWLP_USERDATA) as _);
        }
        _ => return DefWindowProcW(h, m, a, b),
    }
    0
}
#[test]
fn stored_settings() {
    assert_eq!(
        decode(&[10, 0, 50, 95, 24, 100]),
        Some([[10,0,50,50],[95,24,100,50],DEFAULT,DEFAULT,DEFAULT,DEFAULT,DEFAULT,DEFAULT])
    );
    assert!(decode(&[96, 0, 0, 0, 0, 0]).is_none());
    assert!(decode(&[0; 2]).is_none());
    let mut legacy = [0; 15];
    legacy[12..15].copy_from_slice(&[30, 6, 40]);
    assert_eq!(decode(&legacy).unwrap()[5], [30,6,40,50]);
    assert_eq!(decode(&[0; 18]).unwrap()[5], [0,0,0,50]);
    let mut legacy6=[0;18];legacy6[6..9].copy_from_slice(&[21,9,42]);
    assert_eq!(decode(&legacy6).unwrap()[6],[21,9,42,50]);
    assert!(decode(&[0;21]).is_some());let mut current=[DEFAULT;COUNT];current[7]=[15,9,60,82];assert_eq!(decode(&current.concat()),Some(current));assert_eq!(decode(&[0;24]).unwrap()[7][3],50);
}
