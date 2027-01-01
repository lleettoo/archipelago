#![windows_subsystem = "windows"]
use std::{
    cell::RefCell,
    fs,
    ptr::{null, null_mut},
    sync::Mutex,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::*, SystemInformation::*},
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
mod appearance;
mod aqi;
mod airmap;
mod performance;
mod branding;
mod calendar;
mod draw;
mod dot;
mod forecast;
mod glass;
mod location;
mod layout;
mod manager;
mod media;
mod monitor;
mod muse;
mod muse_import;
mod surface;
mod theme;
mod visibility;
mod visualizer;
mod towns;
mod weather;
mod release;
mod updater;
use weather::*;
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn dir() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("DaoPrototype")
}
const COUNT: usize = 8;
const TITLES: [&str; COUNT] = [
    "群島 · 時鐘",
    "群島 · 天氣",
    "群島 · 系統",
    "群島 · 音樂",
    "群島 · Muse",
    "群島 · Dot",
    "群島 · 網路",
    "群島 · 空氣品質",
];
fn avatar_index(i: usize) -> bool { matches!(i,4|5) }
fn island_size(i: usize) -> (i32,i32) {
    if avatar_index(i) { (118,118) } else if i==7 { (340,410) } else if matches!(i,2|6) { (340,64) } else { (340,176) }
}
impl State {
    fn index(&self, h: HWND) -> usize {
        self.wins.iter().position(|v| *v == h).unwrap_or(0)
    }
}
#[derive(Default)]
struct State {
    light: bool,
    muse: muse::Muse,
    dot: dot::Dot,
    stats: monitor::Stats,
    song: media::Song,
    meter: visualizer::Meter,
    hover: visualizer::Hover,
    player: Option<std::sync::mpsc::Sender<media::Command>>,
    render_active: [bool;COUNT],
    media_active: bool,
    muse_timer: bool,
    aqi: aqi::Air,
    expanded: [bool; COUNT],
    shift: [i32; COUNT],
    press: Option<forecast::Press>,
    styles: appearance::Styles,
    sizes: [u8;COUNT],
    locked: [bool;COUNT],
    manager: HWND,
    before: appearance::Styles,
    target: usize,
    panel: HWND,
    search: HWND,
    wins: [HWND; COUNT],

    city: usize,
    data: Option<Weather>,
    status: &'static str,
    hidden: bool,
    enabled: [bool; COUNT],
    tray_ready: bool,
    tray_message: u32,
    pending: Vec<usize>,
}
thread_local! {static S:RefCell<State>=RefCell::default();}
static RESULTS: Mutex<Vec<(usize, Option<Weather>)>> = Mutex::new(Vec::new());
unsafe fn refresh(city: usize) {
    S.with_borrow_mut(|s| {
        s.city = city;
        s.data = cached(city);
        s.status = "讀取中";
        let h = s.wins[1];
        InvalidateRect(h, null(), 0);
        if !s.pending.contains(&city) {
            s.pending.push(city);
            update(city, h as usize)
        }
    });
}
unsafe fn save() {
    S.with_borrow(|s| {
        let mut txt = s.city.to_string();
        for h in s.wins {
            let mut r = std::mem::zeroed::<RECT>();
            if GetWindowRect(h, &mut r) == 0 {
                return;
            }
            txt.push_str(&format!(
                " {} {}",
                r.left + surface::pad(h),
                r.top + surface::pad(h) + s.shift[s.index(h)]
            ));
        }
        let _ = fs::write(dir().join("layout"), txt);
    })
}
unsafe fn menu(h: HWND) {
    let mut p = std::mem::zeroed::<POINT>();
    GetCursorPos(&mut p);
    let menu = CreatePopupMenu();
    AppendMenuW(menu, MF_STRING, 20, w("掛件管理中心").as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    let muse = S.with_borrow(|s| s.index(h) == 4);
    if muse {
        let paused = S.with_borrow(|s| s.muse.paused);
        for (id, text) in [
            (5, "指定點擊啟動程式或捷徑…"),
            (6, "恢復自動偵測 Muse"),
            (7, "匯入自己的形象圖片…"),
            (
                8,
                if paused {
                    "繼續動畫"
                } else {
                    "暫停動畫"
                },
            ),
            (17, "匯入 Muse 圖片與動畫…"),
            (9, "Muse · 待機"),
            (10, "Muse · 工作中"),
            (11, "Muse · 喚醒"),
        ] {
            if (9..=11).contains(&id) && !S.with_borrow(|s| s.muse.has_state((id - 9) as usize)) {
                continue;
            }
            AppendMenuW(menu, MF_STRING, id, w(text).as_ptr());
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
    }
    if S.with_borrow(|s| s.index(h) == 5) {
        AppendMenuW(menu, MF_STRING, 12, w("匯入自己的 Dot 頭像…").as_ptr());
        AppendMenuW(menu, MF_STRING, 13, w("恢復原本 Dot 頭像").as_ptr());
        AppendMenuW(menu,MF_STRING,14,w("設定自己的 Dot 連結…").as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
    }
    if S.with_borrow(|s|s.index(h)==7){AppendMenuW(menu,MF_STRING,15,w("設定環境部 AQI 金鑰…").as_ptr());AppendMenuW(menu,MF_SEPARATOR,0,null());}
    let switches = CreatePopupMenu();
    visibility::append(switches);
    AppendMenuW(menu, MF_POPUP, switches as usize, w("顯示／隱藏掛件").as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    for (id, title) in [
        (4, "外觀設定…"),
        (1, "天氣地點與座標…"),
        (2, "重新整理天氣"),
        (3, "結束「群島」"),
    ] {
        AppendMenuW(menu, MF_STRING, id, w(title).as_ptr());
    }
    AppendMenuW(
        menu,
        MF_STRING,
        16,
        w("天氣資料來源　Open-Meteo ↗").as_ptr(),
    );
    let id = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        h,
        null(),
    );
    DestroyMenu(menu);
    match id {
        100..=107 => visibility::toggle((id-100) as usize),
        5 => muse::choose(h, false),
        6 => {
            S.with_borrow_mut(|s| s.muse.target = None);
            let _ = fs::remove_file(dir().join("muse-target"));
        }
        7 => muse::choose(h, true),
        17 => muse_import::choose(h),
        8 => muse::pause(h),
        9..=11 => {
            muse::state((id - 9) as usize);
            InvalidateRect(h, null(), 0);
        }
        12 => dot::choose(h),
        13 => dot::restore(h),
        14 => release::configure_dot(h),
        15 => release::configure_air(h),
        16 => weather::open_source(h),
        20 | 4 => manager::open(h),
        1 => location::open(h),
        2 => refresh(S.with_borrow(|s| s.city)),
        3 => {
            save();
            PostQuitMessage(0);
        }
        _ => {}
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, a: usize, b: isize) -> isize {
    match m {
        WM_COMMAND if (100..100+COUNT).contains(&a) => visibility::toggle(a-100),
        WM_COMMAND if a == 1 => location::open(h),
        WM_COMMAND if a == 4 || a == 20 => manager::open(h),
        WM_NCHITTEST => {
            let mut r = std::mem::zeroed();
            GetWindowRect(h, &mut r);
            let x = b as i16 as i32 - r.left;
            let y = (b >> 16) as i16 as i32 - r.top;
            return if surface::distance(
                x as f32 + 0.5,
                y as f32 + 0.5,
                r.right - r.left,
                r.bottom - r.top,
                surface::pad(h),
            ) > 0.
            {
                HTTRANSPARENT as isize
            } else {
                HTCLIENT as isize
            };
        }
        WM_LBUTTONDOWN => {performance::sync();forecast::down(h,b);},
        WM_MOUSEMOVE if a & 1 != 0 => forecast::motion(h),
        WM_MOUSEMOVE if S.with_borrow(|s| s.index(h)==3) => visualizer::mouse(h,b),
        0x02A3 if S.with_borrow(|s| s.index(h)==3) => visualizer::leave(h), // WM_MOUSELEAVE
        WM_LBUTTONUP => forecast::up(h),
        WM_CAPTURECHANGED => S.with_borrow_mut(|s| s.press = None),
        WM_MOVE => {
            InvalidateRect(h, null(), 0);
        }
        WM_SIZE => {
            // A single coalesced cleanup after resizing multiple cards.
            let clock=S.with_borrow(|s|s.wins[0]);if !clock.is_null(){SetTimer(clock,3,2000,None);}
            InvalidateRect(h, null(), 0);
        }
        WM_THEMECHANGED | WM_SETTINGCHANGE | WM_DISPLAYCHANGE => {
            if m==WM_DISPLAYCHANGE && S.with_borrow(|s|s.index(h)==0){layout::reclamp();}
            theme::update();
            glass::reset();
            for win in S.with_borrow(|s| s.wins) {
                if !win.is_null() {
                    InvalidateRect(win, null(), 0);
                }
            }
        }
        WM_EXITSIZEMOVE => {
            save();
            InvalidateRect(h, null(), 0);
        }
        WM_NCRBUTTONUP | WM_RBUTTONUP | WM_CONTEXTMENU => menu(h),
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as _,
        WM_CLOSE => {
            save();
            PostQuitMessage(0);
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = std::mem::zeroed::<PAINTSTRUCT>();
            BeginPaint(h, &mut ps);
            let res = S.with_borrow_mut(|s| {
                match s.index(h) {
                    4 => muse::paint(h, s),
                    5 => dot::paint(h, s),
                    i => draw::paint(h, i, s),
                }
            });
            if let Err(e) = res {
                draw::release_target();
                let _ = fs::write(dir().join("render-error"), e.to_string());
            }
            EndPaint(h, &ps);
        }
        m if m == WM_APP + 2 => {
            if matches!(b as u32, WM_LBUTTONUP | WM_RBUTTONUP | WM_CONTEXTMENU) {
                if b as u32==WM_LBUTTONUP {manager::open(h);}else{visibility::tray_menu(h);}
            }
        }
        m if m != 0 && S.with_borrow(|s| s.tray_message == m && s.index(h)==0) => visibility::install(h),
        m if m == WM_APP + 3 => {aqi::received(h);performance::optimize_later();},
        m if m == WM_APP + 4 => performance::wake(h),
        m if m == WM_APP + 5 => release::received(h),
        m if m == WM_APP + 6 => release::welcome(h,true),
        m if m == muse_import::COMPLETE => muse_import::received(h),
        WM_TIMER if a == 9 => {SetTimer(h,9,3600000,None);release::periodic(h);},
        WM_TIMER if a == 8 => performance::retry(h),
        WM_TIMER if a == 7 => aqi::refresh(h),
        m if m == WM_APP + 1 => {
            if let Some(song) = media::take() {
                S.with_borrow_mut(|s| s.song = song);
                visualizer::sync(h);
                InvalidateRect(h, null(), 0);
            }
        }
        WM_TIMER if a == 5 => visualizer::tick_meter(h),
        WM_TIMER if a == 6 => visualizer::tick_hover(h),
        WM_TIMER if a == 4 => {
            if S.with_borrow(|s| s.render_active[4] && !s.muse.paused) {
                S.with_borrow_mut(|s| s.muse.step = s.muse.step.wrapping_add(1));
                InvalidateRect(h, null(), 0);
            }
        }
        WM_APP => {
            for (i, v) in RESULTS.lock().unwrap().drain(..) {
                S.with_borrow_mut(|s| {
                    s.pending.retain(|p| *p != i);
                    if i == s.city {
                        let ok = v.is_some();
                        if ok {
                            s.data = v;
                            s.status = "更新";
                        } else {
                            s.status = "快取";
                        }
                        if s.enabled[1]{SetTimer(h, 2, if ok { 1800000 } else { 60000 }, None);}else{KillTimer(h,2);}
                        InvalidateRect(h, null(), 0);
                    }
                });
            }
            performance::optimize_later();
        }
        WM_TIMER if a == 3 => {
            use windows_sys::Win32::System::Memory::*;
            KillTimer(h, 3);
            // Release idle heap pages after wallpaper decoding or changing the card size.
            let opt = [1u32, 0];
            HeapSetInformation(
                null_mut(),
                HeapOptimizeResources,
                opt.as_ptr().cast(),
                std::mem::size_of_val(&opt),
            );
        }
        WM_TIMER if a == 2 => {
            let (enabled,hidden,city)=S.with_borrow(|s|(s.enabled[1],s.hidden,s.city));
            if !enabled{KillTimer(h,2);}else if hidden{SetTimer(h,2,60000,None);}else{refresh(city);}
        }
        WM_TIMER => {
            theme::update();
            let hide = layout::fullscreen();
            let (changed, wins, enabled) = S.with_borrow_mut(|s| {
                let old = s.hidden;
                s.hidden = hide;
                (hide != old, s.wins, s.enabled)
            });
            if changed {
                for (i, win) in wins.into_iter().enumerate() {
                    ShowWindow(win, if hide || !enabled[i] { SW_HIDE } else { SW_SHOWNOACTIVATE });
                }
                visualizer::sync(wins[3]);
                if hide {visualizer::leave(wins[3]);}
            }
            performance::sync();
            if !hide
                && S.with_borrow(|s| {
                    s.enabled[1] && s.expanded[1]
                        && s.status == "更新"
                        && s.data
                            .as_ref()
                            .is_some_and(|v| v.hour != forecast::taipei_hour())
                })
            {
                refresh(S.with_borrow(|s| s.city));
            }
            if !hide {
                if S.with_borrow(|s|s.render_active[2]||s.render_active[6]) {
                    S.with_borrow_mut(|s| s.stats.update());
                    if S.with_borrow(|s|s.render_active[2]) { InvalidateRect(wins[2], null(), 0); }
                    if S.with_borrow(|s|s.render_active[6]) { InvalidateRect(wins[6], null(), 0); }
                }
                if S.with_borrow(|s|s.render_active[0]) { InvalidateRect(h, null(), 0); }
            }
        }
        WM_DPICHANGED => {
            forecast::dpi_changed((a&0xffff) as u32);
            let r = &*(b as *const RECT);
            SetWindowPos(
                h,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
        _ => return DefWindowProcW(h, m, a, b),
    }
    0
}
fn first_dot_position(area: RECT, used: &[RECT], want: (i32,i32), size: i32, gap: i32) -> (i32,i32) {
    let fits = |(x,y): (i32,i32)| {
        x >= area.left && y >= area.top && x + size <= area.right && y + size <= area.bottom
            && used.iter().all(|r| x+size+gap <= r.left || x >= r.right+gap
                || y+size+gap <= r.top || y >= r.bottom+gap)
    };
    if let Some(m) = used.last() {
        for p in [(m.left-size-gap,m.top.max(area.top)), (m.left,m.bottom+gap),
            (m.right+gap,m.top.max(area.top)), (m.left,m.top-size-gap)] {
            if fits(p) { return p; }
        }
    }
    if fits(want) { return want; }
    let stride = (size + gap).max(1);
    let mut x = area.right-size;
    while x >= area.left {
        let mut y = area.top;
        while y+size <= area.bottom {
            if fits((x,y)) { return (x,y); }
            y += stride;
        }
        x -= stride;
    }
    want
}
#[test]
fn new_dot_avoids_existing_muse() {
    let area=RECT{left:0,top:0,right:1920,bottom:1080};
    let used=[
        RECT{left:1516,top:0,right:1888,bottom:208},
        RECT{left:1345,top:0,right:1553,bottom:208},
    ];
    let (x,y)=first_dot_position(area,&used,(1344,22),176,12);
    assert!(x+176+12<=used[1].left);
    assert!(y>=0 && y+176<=1080);
}
fn capsule_position(area: RECT, used: &[RECT], want: (i32,i32), width: i32, height:i32, gap:i32) -> (i32,i32) {
    let fits=|(x,y):(i32,i32)| x>=area.left && y>=area.top && x+width<=area.right && y+height<=area.bottom &&
        used.iter().all(|r|x+width+gap<=r.left||x>=r.right+gap||y+height+gap<=r.top||y>=r.bottom+gap);
    if fits(want) {return want;}
    let mut x=area.right-width;
    while x>=area.left {let mut y=area.top;while y+height<=area.bottom {if fits((x,y)){return (x,y);}y+=(height+gap).max(1);}x-=(width+gap).max(1);}
    want
}
#[test]
fn split_capsule_sizes() {assert_eq!(island_size(2),(340,64));assert_eq!(island_size(6),(340,64));assert_eq!(island_size(4),(118,118));assert_eq!(island_size(5),(118,118));assert_eq!(island_size(3),(340,176));}
fn main() {
    unsafe {
        let _=windows::Win32::System::Com::CoInitializeEx(None,windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let inst = GetModuleHandleW(null());
        let cls = w("Dao.Island");
        if !FindWindowW(cls.as_ptr(), null()).is_null() {
            return;
        }
        let _ = fs::create_dir_all(dir());
        let _ = windows::Win32::System::WinRT::RoInitialize(
            windows::Win32::System::WinRT::RO_INIT_SINGLETHREADED,
        );
        let first=release::first_run();
        appearance::register();
        manager::register();
        release::register();
        S.with_borrow_mut(|s| {
            s.light = theme::light();
            s.muse = muse::Muse::load();
            s.dot = dot::Dot::load();
            s.enabled = visibility::load();
            s.sizes=layout::load_sizes();s.locked=layout::load_locks();
            s.tray_message=RegisterWindowMessageW(w("TaskbarCreated").as_ptr());
            s.stats.update();
        });
        let layout = fs::read_to_string(dir().join("layout")).unwrap_or_default();
        let nums: Vec<_> = layout
            .split_whitespace()
            .map(|n| n.parse::<i32>().unwrap_or_default())
            .collect();
        let city = layout
            .split_whitespace()
            .next()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        let mut wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: inst,
            lpszClassName: cls.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: branding::icon(32),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        let search = w("Dao.Search");
        wc.lpszClassName = search.as_ptr();
        wc.lpfnWndProc = Some(location::settings);
        wc.hbrBackground = (COLOR_BTNFACE + 1) as _;
        RegisterClassW(&wc);
        let scale = |x: i32| surface::compact_pixels(x,GetDpiForSystem());
        for i in 0..COUNT {
            let (width,height)=island_size(i);
            let rows = ((GetSystemMetrics(SM_CYSCREEN) - scale(60)) / scale(192)).clamp(1, 5);
            let column = i as i32 / rows;
            let row = i as i32 % rows;
            let mut x = nums
                .get(1 + i * 2)
                .copied()
                .unwrap_or(GetSystemMetrics(SM_CXSCREEN) - scale(40 + width + column * 360));
            let mut y = nums
                .get(2 + i * 2)
                .copied()
                .unwrap_or(scale(22 + row * 192));
            let mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as _,
                ..std::mem::zeroed()
            };
            GetMonitorInfoW(mon, &mut info);
            let r = info.rcWork;
            let dpi=layout::monitor_dpi(mon);
            let choice=S.with_borrow(|s|s.sizes[i]);
            let wp=layout::pixels(width,dpi,choice);
            let hp=layout::pixels(height,dpi,choice);
            let padding=surface::compact_pixels(if avatar_index(i){11}else{surface::PAD},dpi);
            x = x.min(r.right - wp).max(r.left);
            y = y.min(r.bottom - hp).max(r.top);
            // The sixth island may be new to a layout saved with five islands.
            // Preserve explicit positions; only choose a free spot for new Dot.
            if i == 5 && nums.get(2+i*2).is_none() {
                let mut used = Vec::new();
                for win in S.with_borrow(|s| s.wins).iter().take(5) {
                    let mut rect = std::mem::zeroed();
                    if !win.is_null() && GetWindowRect(*win,&mut rect) != 0 { used.push(rect); }
                }
                (x,y) = first_dot_position(r,&used,(x,y),wp,scale(12));
            }
            if i==6 && nums.get(2+i*2).is_none() {
                let mut used=Vec::new();
                for win in S.with_borrow(|s|s.wins).iter().take(6) {let mut rect=std::mem::zeroed();if !win.is_null()&&GetWindowRect(*win,&mut rect)!=0{used.push(rect);}}
                if let Some(cpu)=used.get(2) {let candidate=(cpu.left+padding,cpu.bottom+padding+scale(12));(x,y)=capsule_position(r,&used,candidate,wp,hp,scale(6));}
            }
            if i==7 && nums.get(2+i*2).is_none() {
                let mut used=Vec::new();for win in S.with_borrow(|s|s.wins).iter().take(7){let mut rect=std::mem::zeroed();if GetWindowRect(*win,&mut rect)!=0{used.push(rect);}}
                (x,y)=capsule_position(r,&used,(r.left+scale(36),r.top+scale(36)),wp+2*padding,hp+2*padding,scale(12));
            }
            let h = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
                cls.as_ptr(),
                w(TITLES[i]).as_ptr(),
                WS_POPUP,
                x - padding,
                y - padding,
                wp + 2 * padding,
                hp + 2 * padding,
                null_mut(),
                null_mut(),
                inst,
                null(),
            );
            if h.is_null() {
                return;
            }
            S.with_borrow_mut(|s| s.wins[i] = h);

            if S.with_borrow(|s| s.enabled[i]) { ShowWindow(h, SW_SHOWNOACTIVATE); }
            if i == 0 {
                SetTimer(h, 1, 1000, None);
            }
        }
        let wins = S.with_borrow(|s| s.wins);
        visibility::install(wins[0]);
        let desktop_hooks=performance::hook();
        let _=fs::write(dir().join("desktop-hooks"),desktop_hooks.iter().filter(|h|!h.is_null()).count().to_string());
        performance::optimize_later();
        let tx = media::start(wins[3] as usize);
        S.with_borrow_mut(|s| s.player = Some(tx));
        performance::sync();
        aqi::refresh(wins[7]);
        let city=if location::valid(city){city}else{0};
        S.with_borrow_mut(|s|s.city=city);
        if S.with_borrow(|s|s.enabled[1]){refresh(city);}
        SetTimer(wins[0],9,120000,None);
        if first{PostMessageW(wins[0],WM_APP+6,0,0);}
        let mut msg = std::mem::zeroed::<MSG>();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            let dialog=release::dialog();
            let panel = if !dialog.is_null()&&(dialog==msg.hwnd||IsChild(dialog,msg.hwnd)!=0){dialog}else{S.with_borrow(|s| {
                if s.search == msg.hwnd || (!s.search.is_null() && IsChild(s.search, msg.hwnd) != 0)
                {
                    s.search
                } else if s.manager == msg.hwnd || (!s.manager.is_null() && IsChild(s.manager,msg.hwnd)!=0) {
                    s.manager
                } else {
                    s.panel
                }
            })};
            if !panel.is_null()
                && (msg.hwnd == panel || IsChild(panel, msg.hwnd) != 0)
                && IsDialogMessageW(panel, &msg) != 0
            {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        performance::unhook(desktop_hooks);
        visibility::remove(wins[0]);
    }
}
