use super::*;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT,ODS_SELECTED,ODS_FOCUS,TBM_SETPOS,TBM_SETRANGEMAX,TBS_NOTICKS};

const W:i32=660;const H:i32=685;
const NAMES:[&str;COUNT]=["時鐘","天氣","CPU／RAM","音樂","Muse","Dot","網路","空氣品質"];
const INFO:[&str;COUNT]=["本機日期與台灣月曆","即時天氣與預報","處理器、記憶體與島的用量","播放控制與即時音量波形","小八貓及 Muse 啟動","你的 Dot 小島","上傳與下載速度","台灣空品區與即時 AQI"];
#[derive(Default)]
struct Panel{selected:usize,font:HFONT,heading:HFONT,brush:HBRUSH,light:bool}
thread_local!{static P:RefCell<Panel>=RefCell::default();}
#[derive(Clone,Copy)] struct Palette{bg:u32,card:u32,ink:u32,muted:u32,line:u32,accent:u32,active:u32}
fn palette()->Palette{if S.with_borrow(|s|s.light){
    Palette{bg:0xeef3f5,card:0xffffff,ink:0x122b3f,muted:0x506c7c,line:0xd9e4e9,accent:0x006f69,active:0xd7f2ef}
}else{
    Palette{bg:0x142331,card:0x203749,ink:0xf0f9fc,muted:0xb1c7d2,line:0x304b60,accent:0x94efdb,active:0x204b49}
}}
fn rgb(n:u32)->COLORREF{((n&255)<<16)|(n&0xff00)|((n>>16)&255)}
unsafe fn brush(n:u32)->HBRUSH{CreateSolidBrush(rgb(n))}
fn fitted_dpi(dpi:u32,work_w:i32,work_h:i32)->u32{let w=((work_w-16).max(1)*96/W)as u32;let h=((work_h-58).max(1)*96/H)as u32;dpi.min(w).min(h).max(32)}
#[test]
fn manager_fits_high_dpi_work_area(){for dpi in [96,120,144,192,288]{let fit=fitted_dpi(dpi,1920,1022);assert!(fit<=dpi);assert!(W*fit as i32/96+16<=1920);assert!(H*fit as i32/96+58<=1022);}assert_eq!(fitted_dpi(96,1920,1022),96);}
fn selected()->usize{P.with_borrow(|p|p.selected)}
fn preset(id:usize)->[bool;COUNT]{match id{
    250=>[true,true,false,false,false,false,false,false],
    251=>[true,true,true,false,false,false,true,true],
    252=>[true,false,false,true,true,true,false,false],
    _=>[true;COUNT]
}}
pub unsafe fn register(){
    let cls=w("Dao.Manager");
    let wc=WNDCLASSW{lpfnWndProc:Some(proc),lpszClassName:cls.as_ptr(),hInstance:GetModuleHandleW(null()),hCursor:LoadCursorW(null_mut(),IDC_ARROW),hIcon:branding::icon(32),..std::mem::zeroed()};
    RegisterClassW(&wc);
}
pub unsafe fn open(anchor:HWND){
    let (h,i)=S.with_borrow(|s|(s.manager,s.index(anchor)));
    P.with_borrow_mut(|p|p.selected=i);
    if !h.is_null(){update(h);ShowWindow(h,SW_SHOW);SetForegroundWindow(h);return;}
    let old=S.with_borrow(|s|s.panel);if !old.is_null(){SendMessageW(old,WM_CLOSE,0,0);}
    let mon=MonitorFromWindow(anchor,MONITOR_DEFAULTTONEAREST);
    let Some(info)=layout::monitor_info(mon)else{return;};
    let dpi=layout::monitor_dpi(mon);let a=info.rcWork;let fit=fitted_dpi(dpi,a.right-a.left,a.bottom-a.top);let scale=|v:i32|v*fit as i32/96;
    let style=WS_CAPTION|WS_SYSMENU;let mut r=RECT{left:0,top:0,right:scale(W),bottom:scale(H)};
    AdjustWindowRectExForDpi(&mut r,style,0,WS_EX_TOOLWINDOW,dpi);
    let (width,height)=(r.right-r.left,r.bottom-r.top);let a=info.rcWork;
    let h=CreateWindowExW(WS_EX_TOOLWINDOW,w("Dao.Manager").as_ptr(),w("群島 · 掛件管理中心").as_ptr(),style,
        a.left+(a.right-a.left-width).max(0)/2,a.top+(a.bottom-a.top-height).max(0)/2,width,height,null_mut(),null_mut(),GetModuleHandleW(null()),null());
    if !h.is_null(){ShowWindow(h,SW_SHOW);SetForegroundWindow(h);SetFocus(GetDlgItem(h,200+i as i32));}
}
unsafe fn text(h:HWND,id:i32,value:&str){SetWindowTextW(GetDlgItem(h,id),w(value).as_ptr());}
unsafe fn update(h:HWND){
    if h.is_null(){return;}
    let (enabled,sizes,locks,styles)=S.with_borrow(|s|(s.enabled,s.sizes,s.locked,s.styles));
    for i in 0..COUNT{
        text(h,220+i as i32,if enabled[i]{"開啟"}else{"關閉"});
        InvalidateRect(GetDlgItem(h,200+i as i32),null(),1);
        InvalidateRect(GetDlgItem(h,220+i as i32),null(),1);
    }
    let i=selected();let all=i==COUNT;let index=if all{0}else{i};
    text(h,410,if all{"全部掛件"}else{NAMES[index]});text(h,411,if all{"一次調整所有島的玻璃外觀"}else{INFO[index]});
    for id in [240,241,242,262,263]{EnableWindow(GetDlgItem(h,id),(!all) as i32);}
    text(h,264,if all{"✓ 已選取全部掛件外觀"}else{"選取全部掛件外觀"});InvalidateRect(GetDlgItem(h,264),null(),1);
    for n in 0..3{
        text(h,240+n as i32,layout::SIZE_NAMES[n]);InvalidateRect(GetDlgItem(h,240+n as i32),null(),1);
    }
    for n in 0..4{SendMessageW(GetDlgItem(h,300+n as i32),TBM_SETPOS,1,styles[index][n] as _);}
    text(h,263,if !all&&locks[index]{"位置已鎖定"}else{"鎖定位置"});
    text(h,412,&if all{"各島尺寸與位置保持獨立".into()}else{format!("目前尺寸：{}",layout::SIZE_NAMES[sizes[index] as usize])});
    if all {update_global_values(h,styles);}else{update_values(h,styles[index]);}
    InvalidateRect(h,null(),1);
    text(h,270,release::startup_label());text(h,271,release::auto_label());text(h,272,if release::update_ready(){"套用更新"}else{"檢查更新"});text(h,426,&release::status());
    for id in [263,260,261,262,250,251,252,253,270,271,272,273]{InvalidateRect(GetDlgItem(h,id),null(),1);}
}
unsafe fn update_global_values(h:HWND,styles:appearance::Styles){
    update_values(h,styles[0]);for n in 0..4{if styles.iter().any(|v|v[n]!=styles[0][n]){text(h,310+n as i32,"混合");}}
}
unsafe fn update_values(h:HWND,v:appearance::Style){
    text(h,310,&format!("{}%",v[0]));text(h,311,&format!("{} / 24",v[1]));text(h,312,&format!("{}%",v[2]));text(h,313,&format!("{}%",v[3]));
}
pub unsafe fn refresh_if_open(){
    let h=S.with_borrow(|s|s.manager);if h.is_null(){return;}
    let light=S.with_borrow(|s|s.light);
    P.with_borrow_mut(|p|if p.light!=light||p.brush.is_null(){if !p.brush.is_null(){DeleteObject(p.brush as _);}p.brush=brush(palette().bg);p.light=light;});
    update(h);
}
#[derive(Clone)]struct Control{ id:i32,kind:&'static str,t:String,x:i32,y:i32,w:i32,h:i32,style:u32,bold:bool}
fn controls()->Vec<Control>{
    let mut list=Vec::new();
    let mut child=|id,kind,t:&str,x,y,w,h,style,bold|list.push(Control{id,kind,t:t.into(),x,y,w,h,style,bold});
    let btn=WS_TABSTOP|BS_OWNERDRAW as u32;
    child(401,"STATIC","群島 · 掛件管理中心",24,16,610,32,0,true);
    child(402,"STATIC","選擇掛件，直接調整桌面大小、材質和佈局",24,51,610,24,0,false);
    child(403,"STATIC","我的掛件",24,90,248,22,0,true);
    for i in 0..COUNT {let y=119+i as i32*40;child(200+i as i32,"BUTTON",NAMES[i],24,y,156,34,btn,false);child(220+i as i32,"BUTTON","開啟",187,y,80,34,btn,false);}
    child(410,"STATIC","時鐘",310,90,318,33,0,true);
    child(411,"STATIC","",310,123,320,26,0,false);
    child(412,"STATIC","目前尺寸",310,157,320,23,0,false);
    for i in 0..3{child(240+i as i32,"BUTTON",layout::SIZE_NAMES[i],310+i as i32*106,187,98,35,btn,false);}
    child(263,"BUTTON","鎖定位置",310,234,140,34,btn,false);
    child(262,"BUTTON","重置位置",459,234,163,34,btn,false);
    for i in 0..4{
        let y=281+i as i32*55;
        child(420+i as i32,"STATIC",["透明度","玻璃模糊","陰影強度","底色深淺（深）"][i],310,y,218,22,0,false);
        child(310+i as i32,"STATIC","",551,y,72,22,0,false);
        child(300+i as i32,"msctls_trackbar32","",304,y+20,320,30,WS_TABSTOP|TBS_NOTICKS,false);
    }
    child(261,"BUTTON","外觀恢復預設",310,509,156,36,btn,false);
    child(260,"BUTTON","整齊排列",477,509,145,36,btn,false);
    child(264,"BUTTON","選取全部掛件外觀",310,562,312,43,btn,false);
    child(404,"STATIC","快速顯示組合",24,449,245,23,0,true);
    child(250,"BUTTON","極簡",24,479,76,34,btn,false);
    child(251,"BUTTON","資訊",107,479,76,34,btn,false);
    child(252,"BUTTON","陪伴",190,479,77,34,btn,false);
    child(253,"BUTTON","全部顯示",24,521,243,34,btn,false);
    child(270,"BUTTON","開機啟動：關",24,565,118,32,btn,false);
    child(271,"BUTTON","自動更新：關",149,565,118,32,btn,false);
    child(272,"BUTTON","檢查更新",24,603,118,32,btn,false);
    child(273,"BUTTON","使用引導",149,603,118,32,btn,false);
    child(426,"STATIC","",310,620,318,24,0,false);
    child(405,"STATIC","設定自動儲存 · 右鍵或通知區可隨時回來",24,659,610,20,0,false);
    list
}
unsafe fn place(h:HWND,create:bool){
    let dpi=GetDpiForWindow(h);let area=layout::monitor_info(MonitorFromWindow(h,MONITOR_DEFAULTTONEAREST)).map(|i|i.rcWork).unwrap_or(RECT{left:0,top:0,right:1920,bottom:1080});let fit=fitted_dpi(dpi,area.right-area.left,area.bottom-area.top)as i32;let scale=|x:i32|x*fit/96;
    let font=CreateFontW(-scale(14),0,0,0,400,0,0,0,1,0,0,5,0,w("Microsoft JhengHei UI").as_ptr());
    let heading=CreateFontW(-scale(20),0,0,0,600,0,0,0,1,0,0,5,0,w("Microsoft JhengHei UI").as_ptr());
    let (old,old_head)=P.with_borrow_mut(|p|(std::mem::replace(&mut p.font,font),std::mem::replace(&mut p.heading,heading)));
    for c in controls(){
        let child=if create {
            CreateWindowExW(0,w(c.kind).as_ptr(),w(&c.t).as_ptr(),WS_CHILD|WS_VISIBLE|c.style,scale(c.x),scale(c.y),scale(c.w),scale(c.h),h,c.id as _,GetModuleHandleW(null()),null())
        }else{let cwin=GetDlgItem(h,c.id);SetWindowPos(cwin,null_mut(),scale(c.x),scale(c.y),scale(c.w),scale(c.h),SWP_NOACTIVATE|SWP_NOZORDER);cwin};
        SendMessageW(child,WM_SETFONT,if c.bold{heading as _}else{font as _},1);
        if create&&(300..304).contains(&c.id){SendMessageW(child,TBM_SETRANGEMAX,1,appearance::LIMIT[(c.id-300)as usize] as _);}
    }
    if !old.is_null(){DeleteObject(old as _);}if !old_head.is_null(){DeleteObject(old_head as _);}
}
unsafe fn draw(d:&DRAWITEMSTRUCT)->isize{
    let id=d.CtlID as usize;let i=selected();let p=palette();let (enabled,sizes,locks)=S.with_borrow(|s|(s.enabled,s.sizes,s.locked));
    let active=(200..200+COUNT).contains(&id)&&id-200==i
        ||(220..220+COUNT).contains(&id)&&enabled[id-220]||i<COUNT&&(240..243).contains(&id)&&sizes[i]as usize==id-240||i<COUNT&&id==263&&locks[i]||id==264&&i==COUNT;
    let pressed=d.itemState&ODS_SELECTED!=0;
    let fill=if pressed{p.line}else if active{p.active}else{p.card};
    let ink=if d.itemState&4!=0{p.muted}else if active{p.accent}else{p.ink};
    let bg=brush(p.bg);FillRect(d.hDC,&d.rcItem,bg);DeleteObject(bg as _);
    let b=brush(fill);let pen=CreatePen(PS_SOLID,1,rgb(if active{p.accent}else{p.line}));
    let old1=SelectObject(d.hDC,b as _);let old2=SelectObject(d.hDC,pen as _);
    let r=d.rcItem;RoundRect(d.hDC,r.left,r.top,r.right,r.bottom,9,9);
    SelectObject(d.hDC,old1);SelectObject(d.hDC,old2);DeleteObject(b as _);DeleteObject(pen as _);
    let mut name=[0u16;80];let n=GetWindowTextW(d.hwndItem,name.as_mut_ptr(),name.len() as i32);
    let font=P.with_borrow(|p|p.font);let old=SelectObject(d.hDC,font as _);
    SetBkMode(d.hDC,TRANSPARENT as _);SetTextColor(d.hDC,rgb(ink));
    let mut r=d.rcItem;r.left+=5;r.right-=5;
    DrawTextW(d.hDC,name.as_ptr(),n,&mut r,DT_CENTER|DT_VCENTER|DT_SINGLELINE|DT_END_ELLIPSIS);
    SelectObject(d.hDC,old);
    if d.itemState&ODS_FOCUS!=0{let mut f=d.rcItem;InflateRect(&mut f,-3,-3);DrawFocusRect(d.hDC,&f);}
    1
}
unsafe fn warn(h:HWND){MessageBoxW(h,w("設定沒有儲存成功請再試一次").as_ptr(),w("群島").as_ptr(),MB_OK);}
unsafe extern "system" fn proc(h:HWND,m:u32,a:usize,b:isize)->isize{
    match m{
        WM_CREATE=>{
            S.with_borrow_mut(|s|s.manager=h);
            let light=S.with_borrow(|s|s.light);
            P.with_borrow_mut(|p|{p.light=light;p.brush=brush(palette().bg);});
            SendMessageW(h,WM_SETICON,ICON_SMALL as _,branding::icon(16) as _);
            SendMessageW(h,WM_SETICON,ICON_BIG as _,branding::icon(32) as _);
            place(h,true);update(h);
        }
        WM_PAINT=>{let mut ps=std::mem::zeroed();let dc=BeginPaint(h,&mut ps);let mut r=std::mem::zeroed();GetClientRect(h,&mut r);FillRect(dc,&r,P.with_borrow(|p|p.brush));EndPaint(h,&ps);}
        WM_ERASEBKGND=>return 1,
        WM_CTLCOLORSTATIC=>{SetBkMode(a as HDC,TRANSPARENT as _);SetTextColor(a as HDC,rgb(palette().ink));return P.with_borrow(|p|p.brush) as _;}
        WM_DRAWITEM=>return draw(&*(b as *const DRAWITEMSTRUCT)),
        WM_COMMAND=>{
            let id=a&65535;let i=selected();
            if (200..200+COUNT).contains(&id){P.with_borrow_mut(|p|p.selected=id-200);}
            else if id==264{P.with_borrow_mut(|p|p.selected=COUNT);}
            else if (220..220+COUNT).contains(&id){visibility::toggle(id-220);}
            else if i<COUNT&&(240..243).contains(&id){if !layout::size(i,(id-240)as u8){warn(h);}}
            else if (250..=253).contains(&id){let _=visibility::apply(preset(id));}
            else if id==263&&i<COUNT{if !layout::toggle_lock(i){warn(h);}}
            else if id==262&&i<COUNT{if !layout::reset(i){warn(h);}}
            else if id==261{let ok=if i==COUNT{appearance::commit_all(None,appearance::DEFAULT)}else{appearance::commit(i,appearance::DEFAULT)};if !ok{warn(h);}}
            else if id==260{layout::arrange(i.min(COUNT-1));}
            else if id==270{release::toggle_startup(h);}
            else if id==271{release::toggle_auto(h);}
            else if id==272{release::check_now(h);}
            else if id==273{release::welcome(h,false);}
            update(h);
        }
        WM_HSCROLL=>{
            let i=selected();let vals=std::array::from_fn(|n|SendMessageW(GetDlgItem(h,300+n as i32),WM_USER,0,0) as u8);
            if i==COUNT{let id=GetDlgCtrlID(b as HWND);if (300..304).contains(&id){if appearance::commit_all(Some((id-300)as usize),vals){update_global_values(h,S.with_borrow(|s|s.styles));}else{warn(h);update(h);}}}
            else if appearance::commit(i,vals){update_values(h,vals);}else{warn(h);update(h);}
        }
        WM_THEMECHANGED|WM_SETTINGCHANGE=>refresh_if_open(),
        WM_DPICHANGED=>{let suggested=&*(b as *const RECT);let dpi=(a&0xffff)as u32;let mon=MonitorFromPoint(POINT{x:suggested.left,y:suggested.top},MONITOR_DEFAULTTONEAREST);if let Some(info)=layout::monitor_info(mon){let ar=info.rcWork;let fit=fitted_dpi(dpi,ar.right-ar.left,ar.bottom-ar.top);let mut r=RECT{left:0,top:0,right:W*fit as i32/96,bottom:H*fit as i32/96};AdjustWindowRectExForDpi(&mut r,WS_CAPTION|WS_SYSMENU,0,WS_EX_TOOLWINDOW,dpi);let ww=r.right-r.left;let hh=r.bottom-r.top;let x=suggested.left.max(ar.left).min((ar.right-ww).max(ar.left));let y=suggested.top.max(ar.top).min((ar.bottom-hh).max(ar.top));SetWindowPos(h,null_mut(),x,y,ww,hh,SWP_NOACTIVATE|SWP_NOZORDER);}place(h,false);update(h);}
        WM_CLOSE=>{DestroyWindow(h);}
        WM_DESTROY=>{S.with_borrow_mut(|s|s.manager=null_mut());P.with_borrow_mut(|p|{if !p.brush.is_null(){DeleteObject(p.brush as _);}if !p.font.is_null(){DeleteObject(p.font as _);}if !p.heading.is_null(){DeleteObject(p.heading as _);}*p=Panel::default();});performance::optimize_later();}
        _=>return DefWindowProcW(h,m,a,b)
    }
    0
}
#[test]
fn preset_keeps_meaning(){
    assert_eq!(preset(250).iter().filter(|v|**v).count(),2);
    assert!(preset(251)[2]&&preset(251)[6]&&!preset(251)[5]);
    assert!(preset(252)[4]&&preset(252)[5]&&preset(252)[3]);
    assert_eq!(preset(253),[true;COUNT]);
}
