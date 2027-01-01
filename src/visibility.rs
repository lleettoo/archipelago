use super::*;

const ICON_ID: u32=1;
pub fn decode(bytes: &[u8]) -> Option<[bool;COUNT]> {
    if !matches!(bytes.len(),6|7|8) || bytes.iter().any(|b| *b>1) {return None;}
    Some(std::array::from_fn(|i| bytes.get(i).copied().unwrap_or(if i==7 {1}else{bytes[2]})==1))
}
pub fn load() -> [bool;COUNT] {
    fs::read(dir().join("visibility")).ok().and_then(|b|decode(&b)).unwrap_or([true;COUNT])
}
fn persist(v: [bool;COUNT]) -> std::io::Result<()> {
    fs::write(dir().join("visibility"),v.map(u8::from))
}
fn data(h: HWND) -> NOTIFYICONDATAW {
    let mut d:NOTIFYICONDATAW=unsafe{std::mem::zeroed()};
    d.cbSize=std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd=h; d.uID=ICON_ID; d
}
pub unsafe fn install(h: HWND) {
    let mut d=data(h);
    d.uFlags=NIF_MESSAGE|NIF_ICON|NIF_TIP;
    d.uCallbackMessage=WM_APP+2;
    d.hIcon=branding::icon(16);
    let tip=w("群島 · 掛件管理中心");
    d.szTip[..tip.len()].copy_from_slice(&tip);
    let ready=Shell_NotifyIconW(NIM_ADD,&d)!=0 || Shell_NotifyIconW(NIM_MODIFY,&d)!=0;
    let (show, clock)=S.with_borrow_mut(|s| {
        s.tray_ready=ready;
        if !ready&&!s.enabled.iter().any(|v|*v) {
            s.enabled[0]=true;
            let _=persist(s.enabled);
            (true,s.wins[0])
        } else {(false,s.wins[0])}
    });
    if show {ShowWindow(clock,SW_SHOWNOACTIVATE);}
}
pub unsafe fn remove(h: HWND) {
    Shell_NotifyIconW(NIM_DELETE,&data(h));
}
pub unsafe fn append(menu: HMENU) {
    let enabled=S.with_borrow(|s|s.enabled);
    for i in 0..COUNT {
        AppendMenuW(menu,MF_STRING|if enabled[i]{MF_CHECKED}else{MF_UNCHECKED},100+i,w(TITLES[i]).as_ptr());
    }
}
pub unsafe fn tray_menu(h: HWND) {
    let menu=CreatePopupMenu();
    AppendMenuW(menu,MF_STRING,20,w("掛件管理中心").as_ptr());
    AppendMenuW(menu,MF_SEPARATOR,0,null());
    append(menu);
    AppendMenuW(menu,MF_SEPARATOR,0,null());
    AppendMenuW(menu,MF_STRING,3,w("結束「群島」").as_ptr());
    let mut p=std::mem::zeroed();
    GetCursorPos(&mut p);
    SetForegroundWindow(h);
    let id=TrackPopupMenu(menu,TPM_RETURNCMD|TPM_RIGHTBUTTON,p.x,p.y,0,h,null());
    PostMessageW(h,WM_NULL,0,0);
    DestroyMenu(menu);
    if (100..100+COUNT as u32).contains(&(id as u32)) {
        toggle(id as usize-100)
    } else if id==20 {
        manager::open(h);
    } else if id==3 {
        save(); PostQuitMessage(0);
    }
}
pub unsafe fn toggle(i: usize) {
    if i>=COUNT {return;}
    let mut prefs=S.with_borrow(|s|s.enabled);prefs[i]=!prefs[i];let _=apply(prefs);
}
pub unsafe fn apply(prefs:[bool;COUNT])->bool{
    let (old,wins,hidden,tray)=S.with_borrow(|s|(s.enabled,s.wins,s.hidden,s.tray_ready));
    if !tray&&!prefs.iter().any(|v|*v){MessageBoxW(wins[0],w("通知區圖示尚未就緒請至少保留一個掛件").as_ptr(),w("群島").as_ptr(),MB_OK);return false;}
    if persist(prefs).is_err(){MessageBoxW(wins[0],w("無法儲存顯示設定").as_ptr(),w("群島").as_ptr(),MB_OK);return false;}
    S.with_borrow_mut(|s|s.enabled=prefs);
    for i in 0..COUNT{
        if prefs[i]==old[i]{continue;}
        if prefs[i]&&!hidden{ShowWindow(wins[i],SW_SHOWNOACTIVATE);InvalidateRect(wins[i],null(),0);}else{ShowWindow(wins[i],SW_HIDE);}
    }
    if old[3]!=prefs[3]{visualizer::sync(wins[3]);if !prefs[3]{visualizer::leave(wins[3]);}}
    performance::sync();
    if old[1]!=prefs[1] { if prefs[1]{refresh(S.with_borrow(|s|s.city));}else{KillTimer(wins[1],2);} }
    if old[7]!=prefs[7] { if prefs[7]{aqi::refresh(wins[7]);}else{KillTimer(wins[7],7);} }
    manager::refresh_if_open();
    true
}
#[test]
fn visibility_round_trip() {
    assert_eq!(decode(&[1,0,1,0,1,0]),Some([true,false,true,false,true,false,true,true]));
    assert_eq!(decode(&[0;COUNT]),Some([false;COUNT]));
    assert_eq!(decode(&[1,1,0,1,1,1]).unwrap()[6],false);
    assert!(decode(&[1,0]).is_none());
    assert!(decode(&[1,1,1,1,1,2]).is_none());
}
