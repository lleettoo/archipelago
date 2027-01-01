use super::*;
use crate::towns::TOWNS;
// Above the maximum encoded custom coordinate. Never key a cache by list order.
const TOWN_BASE: usize = 1_000_000_000_000_000;
fn town_index(id: usize) -> Option<usize> {
    let code = id.checked_sub(TOWN_BASE)?;
    TOWNS.binary_search_by_key(&code, |row| row.0).ok()
}
fn named(id: usize) -> bool {
    id < PLACES.len() || town_index(id).is_some()
}
pub fn valid(id: usize) -> bool {
    id <= encode(90., 180.).unwrap() || town_index(id).is_some()
}
pub fn name(id: usize) -> String {
    if let Some(idx) = town_index(id) {
        let (_, city, town, ..) = TOWNS[idx];
        return format!("{city}{town}");
    }
    PLACES.get(id).map(|p| p.0).unwrap_or("自訂座標").to_owned()
}
fn search(query: &str) -> Vec<usize> {
    let q = query
        .split_whitespace()
        .collect::<String>()
        .replace('台', "臺");
    let mut results = Vec::new();
    for (i, &(city, ..)) in PLACES.iter().enumerate() {
        if weather::matches(i, &q) {
            results.push(i);
        }
        let short = city.trim_end_matches(['市', '縣']);
        for &(code, parent, town, ..) in TOWNS {
            if city != parent {
                continue;
            }
            let district = town.replace('台', "臺");
            if city.contains(&q)
                || district.contains(&q)
                || format!("{city}{district}").contains(&q)
                || format!("{short}{district}").contains(&q)
            {
                results.push(TOWN_BASE + code);
            }
        }
    }
    results
}

// x64 location IDs preserve existing city indices and isolate outstanding
// requests and cache entries for different custom points.
const BASE: usize = 36_000_001;
pub fn encode(lat: f64, lon: f64) -> Option<usize> {
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    Some(
        PLACES.len()
            + ((lat + 90.) * 1e5).round() as usize * BASE
            + ((lon + 180.) * 1e5).round() as usize,
    )
}
pub fn coords(i: usize) -> (f64, f64) {
    if let Some(&(_, a, b)) = PLACES.get(i) {
        return (a as f64, b as f64);
    }
    if let Some(idx) = town_index(i) {
        let (_, _, _, a, b) = TOWNS[idx];
        return (a, b);
    }
    let n = i - PLACES.len();
    (
        (n / BASE) as f64 / 1e5 - 90.,
        (n % BASE) as f64 / 1e5 - 180.,
    )
}
unsafe fn text(h: HWND, id: i32) -> String {
    let mut buf = [0; 160];
    let n = GetWindowTextW(GetDlgItem(h, id), buf.as_mut_ptr(), 160);
    String::from_utf16_lossy(&buf[..n as usize])
        .trim()
        .to_owned()
}
unsafe fn fields(h: HWND, i: usize) {
    let (a, b) = coords(i);
    SetWindowTextW(GetDlgItem(h, 13), w(&format!("{a:.5}")).as_ptr());
    SetWindowTextW(GetDlgItem(h, 14), w(&format!("{b:.5}")).as_ptr());
}
unsafe fn selection(h: HWND) -> Option<usize> {
    let list = GetDlgItem(h, 11);
    let row = SendMessageW(list, LB_GETCURSEL, 0, 0);
    if row < 0 {
        return None;
    }
    let i = SendMessageW(list, LB_GETITEMDATA, row as _, 0) as usize;
    named(i).then_some(i)
}
unsafe fn filter(h: HWND, initial: Option<usize>) {
    let list = GetDlgItem(h, 11);
    let q = text(h, 10);
    SendMessageW(list, WM_SETREDRAW, 0, 0);
    SendMessageW(list, LB_RESETCONTENT, 0, 0);
    let mut selected = 0;
    for i in search(&q) {
        let row = SendMessageW(list, LB_ADDSTRING, 0, w(&name(i)).as_ptr() as _);
        SendMessageW(list, LB_SETITEMDATA, row as _, i as _);
        if initial == Some(i) {
            selected = row;
        }
    }
    SendMessageW(list, LB_SETCURSEL, selected as _, 0);
    SendMessageW(list, WM_SETREDRAW, 1, 0);
    InvalidateRect(list, null(), 1);
    if let Some(i) = initial.or_else(|| selection(h)) {
        fields(h, i);
        SetWindowTextW(GetDlgItem(h, 21), w("搜尋縣市、鄉鎮市區").as_ptr());
        if !named(i) {
            SendMessageW(list, LB_SETCURSEL, usize::MAX, 0);
        }
    } else {
        SetWindowTextW(
            GetDlgItem(h, 21),
            w("查無地區，請試試縣市或鄉鎮名稱").as_ptr(),
        );
        for id in [13, 14] {
            SetWindowTextW(GetDlgItem(h, id), w("").as_ptr());
        }
    }
}
unsafe fn commit(h: HWND) {
    let point = text(h, 13)
        .parse()
        .ok()
        .zip(text(h, 14).parse().ok())
        .and_then(|(a, b)| encode(a, b));
    let Some(point) = point else {
        MessageBoxW(
            h,
            w("請輸入有效座標。緯度為 -90 至 90，經度為 -180 至 180。").as_ptr(),
            w("天氣島").as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
        return;
    };
    let i = selection(h)
        .filter(|i| {
            let (a, b) = coords(*i);
            encode(a, b) == Some(point)
        })
        .unwrap_or(point);
    refresh(i);
    save();
    DestroyWindow(h);
}
pub unsafe fn open(owner: HWND) {
    let old = S.with_borrow(|s| s.search);
    if !old.is_null() {
        ShowWindow(old, SW_RESTORE);
        SetForegroundWindow(old);
        SetFocus(GetDlgItem(old, 10));
        return;
    }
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
        right: scale(348),
        bottom: scale(424),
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
        w("Dao.Search").as_ptr(),
        w("天氣島　地點與座標").as_ptr(),
        style,
        x.min(area.right - width).max(area.left),
        r.top.min(area.bottom - height).max(area.top),
        width,
        height,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    if !h.is_null() {
        S.with_borrow_mut(|s| s.search = h);
        ShowWindow(h, SW_SHOW);
        SetForegroundWindow(h);
        SetFocus(GetDlgItem(h, 10));
    }
}
pub unsafe extern "system" fn settings(h: HWND, m: u32, a: usize, b: isize) -> isize {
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
            let edit = WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32;
            for (id, kind, title, x, y, width, height, style) in [
                (21, "STATIC", "搜尋縣市、鄉鎮市區", 18, 14, 310, 22, 0),
                (10, "EDIT", "", 18, 40, 312, 28, edit),
                (
                    11,
                    "LISTBOX",
                    "",
                    18,
                    78,
                    312,
                    156,
                    WS_TABSTOP | WS_BORDER | WS_VSCROLL | LBS_NOTIFY as u32,
                ),
                (22, "STATIC", "緯度", 18, 242, 150, 22, 0),
                (23, "STATIC", "經度", 180, 242, 150, 22, 0),
                (13, "EDIT", "", 18, 267, 150, 28, edit),
                (14, "EDIT", "", 180, 267, 150, 28, edit),
                (
                    24,
                    "STATIC",
                    "選取地區即帶入代表點，可手動微調。座標會傳給 Open-Meteo，時間以臺灣為準。",
                    18,
                    308,
                    312,
                    54,
                    0,
                ),
                (2, "BUTTON", "取消", 18, 371, 100, 34, WS_TABSTOP),
                (
                    1,
                    "BUTTON",
                    "套用地點",
                    130,
                    371,
                    200,
                    34,
                    WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
                ),
            ] {
                let c = CreateWindowExW(
                    0,
                    w(kind).as_ptr(),
                    w(title).as_ptr(),
                    style | WS_VISIBLE | WS_CHILD,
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
            }
            filter(h, Some(S.with_borrow(|s| s.city)));
        }
        WM_COMMAND => match (a & 65535, a >> 16) {
            (10, 0x300) => filter(h, None),
            (11, 1) => {
                if let Some(i) = selection(h) {
                    fields(h, i)
                }
            }
            (1, _) | (11, 2) => commit(h),
            (2, _) => {
                DestroyWindow(h);
            }
            _ => {}
        },
        WM_DESTROY => {
            S.with_borrow_mut(|s| s.search = null_mut());
            DeleteObject(GetWindowLongPtrW(h, GWLP_USERDATA) as _);
        }
        _ => return DefWindowProcW(h, m, a, b),
    }
    0
}
#[test]
fn location_ids() {
    for (a, b) in [(25.033, 121.5654), (-90., -180.), (90., 180.)] {
        let id = encode(a, b).unwrap();
        let (x, y) = coords(id);
        assert!((a - x).abs() < 0.00001 && (b - y).abs() < 0.00001);
    }
    assert!(encode(f64::NAN, 0.).is_none());
    assert!(encode(91., 121.).is_none());
    assert!(encode(0., 181.).is_none());
}

#[test]
fn district_search() {
    let all = search("");
    assert_eq!(all.len(), 390);
    for &id in &all {
        assert!(valid(id));
        let (a, b) = coords(id);
        assert!((21.8..26.5).contains(&a) && (118.0..122.1).contains(&b));
    }
    let ids = search("信義區");
    assert_eq!(ids.len(), 2);
    assert_ne!(name(ids[0]), name(ids[1]));
    assert_ne!(coords(ids[0]), coords(ids[1]));
    assert_eq!(search("台北 信義"), search("臺北市信義區"));
    let id = search("板橋")[0];
    assert_eq!(name(id), "新北市板橋區");
    assert_eq!(coords(id), (25.01167, 121.45779));
    assert_eq!(search("阿里山鄉").len(), 1);
    assert_eq!(search("竹北市").len(), 1);
    assert_eq!(search("埔里鎮").len(), 1);
    assert!(!valid(TOWN_BASE));
}
