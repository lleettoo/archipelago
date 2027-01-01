use super::*;

pub const GAP:i32=14;
pub const SIZE_NAMES:[&str;3]=["S 小","M 標準","L 大"];
const SIZE_PCT:[i64;3]=[80,100,120];
pub fn pixels(dip:i32,dpi:u32,choice:u8)->i32{
    ((dip as i64*dpi as i64*3*SIZE_PCT[choice.min(2) as usize]+19200)/38400) as i32
}
fn decode_sizes(b:&[u8])->Option<[u8;COUNT]>{
    if !matches!(b.len(),7|8)||b.iter().any(|v|*v>2){return None;}Some(std::array::from_fn(|i|b.get(i).copied().unwrap_or(1)))
}
fn decode_locks(b:&[u8])->Option<[bool;COUNT]>{
    if !matches!(b.len(),7|8)||b.iter().any(|v|*v>1){return None;}Some(std::array::from_fn(|i|b.get(i).copied().unwrap_or(0)==1))
}
pub fn load_sizes()->[u8;COUNT]{fs::read(dir().join("sizes")).ok().and_then(|b|decode_sizes(&b)).unwrap_or([1;COUNT])}
pub fn load_locks()->[bool;COUNT]{fs::read(dir().join("locks")).ok().and_then(|b|decode_locks(&b)).unwrap_or([false;COUNT])}
pub unsafe fn monitor_info(mon:HMONITOR)->Option<MONITORINFO>{
    let mut info=MONITORINFO{cbSize:std::mem::size_of::<MONITORINFO>() as _,..std::mem::zeroed()};
    if GetMonitorInfoW(mon,&mut info)!=0{Some(info)}else{None}
}
pub unsafe fn monitor_dpi(mon:HMONITOR)->u32{
    let(mut x,mut y)=(0,0);
    if GetDpiForMonitor(mon,MDT_EFFECTIVE_DPI,&mut x,&mut y)==0&&x>0{x}else{GetDpiForSystem()}
}
unsafe fn rect(h:HWND)->Option<RECT>{
    let mut r=std::mem::zeroed();if GetWindowRect(h,&mut r)!=0{Some(r)}else{None}
}
unsafe fn content(h:HWND)->Option<RECT>{
    let mut r=rect(h)?;let p=surface::pad(h);r.left+=p;r.top+=p;r.right-=p;r.bottom-=p;Some(r)
}
fn fit(x:i32,lo:i32,hi:i32,size:i32)->i32{x.clamp(lo,(hi-size).max(lo))}
fn nearest(base:i32,candidates:impl Iterator<Item=i32>,threshold:i32)->i32{
    candidates.filter(|x|(i64::from(*x)-i64::from(base)).abs()<=i64::from(threshold))
        .min_by_key(|x|(i64::from(*x)-i64::from(base)).abs()).unwrap_or(base)
}
fn near(a0:i32,a1:i32,b0:i32,b1:i32,margin:i32)->bool{a0<=b1+margin&&a1>=b0-margin}
fn snap(area:RECT,peers:&[RECT],x:i32,y:i32,w:i32,h:i32,gap:i32,threshold:i32)->(i32,i32){
    let mut xs=vec![area.left,area.right-w];
    let mut ys=vec![area.top,area.bottom-h];
    for r in peers {
        if near(y,y+h,r.top,r.bottom,gap+threshold){
            xs.extend([r.left,r.right-w,r.left-w-gap,r.right+gap,(r.left+r.right-w)/2]);
        }
        if near(x,x+w,r.left,r.right,gap+threshold){
            ys.extend([r.top,r.bottom-h,r.top-h-gap,r.bottom+gap,(r.top+r.bottom-h)/2]);
        }
    }
    let nx=nearest(x,xs.into_iter(),threshold);let ny=nearest(y,ys.into_iter(),threshold);
    (fit(nx,area.left,area.right,w),fit(ny,area.top,area.bottom,h))
}
pub unsafe fn drag(h:HWND,x:i32,y:i32,pointer:POINT)->(i32,i32){
    let Some(r)=content(h)else{return(x,y)};
    let pad=surface::pad(h);let mon=MonitorFromPoint(pointer,MONITOR_DEFAULTTONEAREST);
    let Some(info)=monitor_info(mon)else{return(x,y)};
    let dpi=monitor_dpi(mon) as i32;
    let (wins,enabled)=S.with_borrow(|s|(s.wins,s.enabled));
    let peers=wins.into_iter().zip(enabled).filter_map(|(other,on)|if on&&other!=h&&IsWindowVisible(other)!=0{content(other)}else{None}).collect::<Vec<_>>();
    let (cx,cy)=snap(info.rcWork,&peers,x+pad,y+pad,r.right-r.left,r.bottom-r.top,(GAP*dpi/96).max(5),(12*dpi/96).max(5));
    (cx-pad,cy-pad)
}
pub unsafe fn size(i:usize,value:u8)->bool{
    if i>=COUNT||value>2{return false;}
    let (mut prefs,wins,expanded,shift)=S.with_borrow(|s|(s.sizes,s.wins,s.expanded,s.shift));
    if prefs[i]==value{return true;}
    let h=wins[i];let Some(r)=content(h)else{return false;};
    let dpi=GetDpiForWindow(h);
    let Some(info)=monitor_info(MonitorFromWindow(h,MONITOR_DEFAULTTONEAREST))else{return false;};
    let (w,mut height)=island_size(i);
    if expanded[i]{height=if i==0{calendar::HEIGHT}else if i==1{forecast::HEIGHT}else{height};}
    let w=pixels(w,dpi,value).max(1);let ht=pixels(height,dpi,value).max(1);let pad=surface::pad(h);
    let x=fit(r.left,info.rcWork.left,info.rcWork.right,w);
    let anchor=r.top+shift[i];let y=fit(anchor,info.rcWork.top,info.rcWork.bottom,ht);
    let old=prefs;prefs[i]=value;
    if fs::write(dir().join("sizes"),prefs).is_err(){return false;}
    if SetWindowPos(h,null_mut(),x-pad,y-pad,w+2*pad,ht+2*pad,SWP_NOACTIVATE|SWP_NOZORDER)==0{
        let _=fs::write(dir().join("sizes"),old);return false;
    }
    S.with_borrow_mut(|s|{s.sizes=prefs;s.shift[i]=if expanded[i]{anchor-y}else{0};});
    save();InvalidateRect(h,null(),0);true
}
pub fn toggle_lock(i:usize)->bool{
    if i>=COUNT{return false;}let mut locks=S.with_borrow(|s|s.locked);locks[i]=!locks[i];
    if fs::write(dir().join("locks"),locks.map(u8::from)).is_err(){return false;}
    S.with_borrow_mut(|s|s.locked=locks);true
}
pub unsafe fn reclamp(){
    let wins=S.with_borrow(|s|s.wins);let mut changed=false;
    for h in wins { if h.is_null(){continue;}let Some(r)=content(h)else{continue;};
        let Some(info)=monitor_info(MonitorFromWindow(h,MONITOR_DEFAULTTONEAREST))else{continue;};
        let x=fit(r.left,info.rcWork.left,info.rcWork.right,r.right-r.left);
        let y=fit(r.top,info.rcWork.top,info.rcWork.bottom,r.bottom-r.top);
        if x!=r.left||y!=r.top{let p=surface::pad(h);changed|=SetWindowPos(h,null_mut(),x-p,y-p,0,0,SWP_NOSIZE|SWP_NOACTIVATE|SWP_NOZORDER)!=0;}
    }
    if changed{save();}
}
pub unsafe fn reset(i:usize)->bool{
    if i>=COUNT{return false;}
    let (wins,enabled)=S.with_borrow(|s|(s.wins,s.enabled));let h=wins[i];let Some(r)=rect(h)else{return false;};
    let Some(info)=monitor_info(MonitorFromWindow(h,MONITOR_DEFAULTTONEAREST))else{return false;};
    let gap=(GAP*GetDpiForWindow(h) as i32/96).max(6);let area=info.rcWork;
    let peers=wins.into_iter().enumerate().filter_map(|(j,o)|if j!=i&&enabled[j]{rect(o)}else{None}).collect::<Vec<_>>();
    let (w,ht)=(r.right-r.left,r.bottom-r.top);let want=(area.right-w-gap,area.top+gap);
    let (x,y)=capsule_position(area,&peers,want,w,ht,gap);
    let x=fit(x,area.left,area.right,w);let y=fit(y,area.top,area.bottom,ht);
    if SetWindowPos(h,null_mut(),x,y,0,0,SWP_NOSIZE|SWP_NOACTIVATE|SWP_NOZORDER)==0{return false;}
    S.with_borrow_mut(|s|s.shift[i]=0);save();true
}
pub unsafe fn arrange(anchor:usize) {
    let (wins,enabled)=S.with_borrow(|s|(s.wins,s.enabled));
    let h=wins[anchor.min(COUNT-1)];let mon=MonitorFromWindow(h,MONITOR_DEFAULTTONEAREST);
    let Some(info)=monitor_info(mon)else{return};let a=info.rcWork;let gap=(GAP*monitor_dpi(mon) as i32/96).max(6);
    let mut right=a.right-gap;let mut y=a.top+gap;let mut col=0;
    for i in [0,1,2,6,3,4,5,7]{
        if !enabled[i]{continue;}let h=wins[i];let Some(r)=rect(h)else{continue};
        let (w,ht)=(r.right-r.left,r.bottom-r.top);
        if y+ht>a.bottom-gap && col>0{right-=col+gap;col=0;y=a.top+gap;}
        let x=fit(right-w,a.left,a.right,w);let yy=fit(y,a.top,a.bottom,ht);
        SetWindowPos(h,null_mut(),x,yy,0,0,SWP_NOSIZE|SWP_NOACTIVATE|SWP_NOZORDER);
        S.with_borrow_mut(|s|s.shift[i]=0);
        y=yy+ht+gap;col=col.max(w);
    }
    save();
}
fn covers(r:RECT,m:RECT)->bool{
    (r.left-m.left).abs()<=3&&(r.right-m.right).abs()<=3&&(r.top-m.top).abs()<=3&&(r.bottom-m.bottom).abs()<=3
}
pub unsafe fn fullscreen()->bool{
    let h=GetForegroundWindow();if performance::shell_desktop(h){return false;}
    let mut state=0;SHQueryUserNotificationState(&mut state);
    if state==QUNS_RUNNING_D3D_FULL_SCREEN||state==QUNS_PRESENTATION_MODE{return true;}
    if h.is_null()||h==GetShellWindow()||h==GetDesktopWindow()||IsIconic(h)!=0||IsWindowVisible(h)==0{return false;}
    if S.with_borrow(|s|s.wins.contains(&h)||s.manager==h){return false;}
    let style=GetWindowLongPtrW(h,GWL_STYLE) as u32;
    if style&WS_CAPTION!=0{return false;}
    let Some(r)=rect(h)else{return false};let Some(info)=monitor_info(MonitorFromWindow(h,MONITOR_DEFAULTTONEAREST))else{return false;};
    covers(r,info.rcMonitor)
}
#[test]
fn all_islands_scale_at_high_dpi(){for i in 0..COUNT{let (w,h)=island_size(i);for size in 0..3{let base=pixels(w,96,size);for dpi in [120,144,192,288]{let pw=pixels(w,dpi,size);let ph=pixels(h,dpi,size);assert!(pw>0&&ph>0);assert!((pw*96-base*dpi as i32).abs()<=192+96);let pad=surface::compact_pixels(if avatar_index(i){11}else{surface::PAD},dpi);let ww=pw+2*pad;let hh=ph+2*pad;assert!(surface::distance(ww as f32/2.,hh as f32/2.,ww,hh,pad)<0.);assert!(surface::distance(0.,0.,ww,hh,pad)>0.);}}}}
#[test]
fn profiles_and_snap(){
    assert_eq!(pixels(340,96,0),204);assert_eq!(pixels(340,96,1),255);assert_eq!(pixels(340,96,2),306);
    assert_eq!(decode_sizes(&[1,2,0,1,1,0,1]).unwrap()[1],2);
    assert!(decode_sizes(&[3;COUNT]).is_none());assert_eq!(decode_locks(&[0;COUNT]),Some([false;COUNT]));
    let area=RECT{left:-1920,top:0,right:0,bottom:1080};
    let peers=[RECT{left:-400,top:100,right:-150,bottom:250}];
    assert_eq!(snap(area,&peers,-397,266,250,100,14,12),(-400,264));
    assert_eq!(snap(area,&[],-1914,3,220,100,14,12),(-1920,0));
    assert!(covers(area,area));
    assert!(!covers(RECT{bottom:1040,..area},area));
}
