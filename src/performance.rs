use super::*;
// Normal desktop-order windows, never topmost over applications.
pub unsafe fn shell_desktop(h:HWND)->bool{
 if h.is_null(){return false;} if h==GetShellWindow()||h==GetDesktopWindow(){return true;}
 let mut name=[0u16;64];let n=GetClassNameW(h,name.as_mut_ptr(),64);
 if n<=0{return false;}
 let name=String::from_utf16_lossy(&name[..n as usize]);
 if name=="SmoothShell"{
   // A desktop enhancement also provides a full-monitor shell surface. It is not a game.
   let mut pid=0;GetWindowThreadProcessId(h,&mut pid);let mut r=std::mem::zeroed();
   let Some(info)=layout::monitor_info(MonitorFromWindow(h,MONITOR_DEFAULTTONEAREST))else{return false;};
   if GetWindowRect(h,&mut r)==0||r.left!=info.rcMonitor.left||r.top!=info.rcMonitor.top||r.right!=info.rcMonitor.right||r.bottom!=info.rcMonitor.bottom{return false;}
   let mut tray=null_mut();loop{tray=FindWindowExW(null_mut(),tray,w("Shell_TrayWnd").as_ptr(),null());if tray.is_null(){break;}let mut p=0;GetWindowThreadProcessId(tray,&mut p);if p!=0&&p==pid{return true;}}
   return false;
 }
 if !matches!(name.as_str(),"Progman"|"WorkerW"){return false;}
 let mut a=0;let mut b=0;GetWindowThreadProcessId(h,&mut a);GetWindowThreadProcessId(GetShellWindow(),&mut b);
 a!=0&&a==b
}
unsafe fn visible(h:HWND)->bool{
 if h.is_null()||IsWindowVisible(h)==0||IsIconic(h)!=0{return false;}
 let mut r=std::mem::zeroed();if GetWindowRect(h,&mut r)==0{return false;}
 let x=r.left+(r.right-r.left)/2;let y=r.top+(r.bottom-r.top)/2;
 let dx=(r.right-r.left)/4;let dy=(r.bottom-r.top)/4;
 [(x,y),(x-dx,y),(x+dx,y),(x,y-dy),(x,y+dy)].iter().any(|&(x,y)|WindowFromPoint(POINT{x,y})==h)
}
unsafe fn restore_desktop()->bool{
 let (wins,enabled,hidden)=S.with_borrow(|s|(s.wins,s.enabled,s.hidden));
 let foreground=GetForegroundWindow();
 let desktop=shell_desktop(foreground);
 let initial=INITIAL_PLACEMENT.with(|v|v.replace(false));
 let flags=SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE|SWP_NOOWNERZORDER;
 if desktop{
   if hidden{S.with_borrow_mut(|s|s.hidden=false);}
   // Explorer can temporarily move the desktop into the topmost z-order band on Win+D.
   // Follow that band only while the desktop owns foreground; other apps are never forced behind us.
   let shell_band=GetWindowLongPtrW(foreground,GWL_EXSTYLE) as u32&WS_EX_TOPMOST!=0;
   let entering=!DESKTOP_BAND.with(|b|b.replace(true));
   let mut anchor=GetWindow(foreground,GW_HWNDPREV);
   for _ in 0..256{if anchor.is_null()||(!wins.contains(&anchor)&&GetWindowLongPtrW(anchor,GWL_EXSTYLE) as u32&WS_EX_TOPMOST!=0){break;}anchor=GetWindow(anchor,GW_HWNDPREV);}
   for (i,h) in wins.into_iter().enumerate(){if enabled[i]&&!h.is_null(){
      let top=GetWindowLongPtrW(h,GWL_EXSTYLE) as u32&WS_EX_TOPMOST!=0;
      let mut rect=std::mem::zeroed();let covered_by_shell=GetWindowRect(h,&mut rect)!=0&&shell_desktop(GetAncestor(WindowFromPoint(POINT{x:(rect.left+rect.right)/2,y:(rect.top+rect.bottom)/2}),GA_ROOT));
      // Win+D may put Progman in a desktop z-order band without WS_EX_TOPMOST.
      // If the desktop itself covers a card, explicitly move just that card into the
      // topmost band while the desktop owns foreground; keep it there until app restore.
      let promote=shell_band||covered_by_shell||top;
      let needs=IsIconic(h)!=0||IsWindowVisible(h)==0||covered_by_shell||(promote&&!top)||(shell_band&&entering);
      if needs{
        if IsIconic(h)!=0||IsWindowVisible(h)==0{ShowWindow(h,SW_SHOWNOACTIVATE);}
        let z=if promote{HWND_TOPMOST}else{HWND_BOTTOM};
        SetWindowPos(h,z,0,0,0,0,flags|SWP_SHOWWINDOW);
        if promote&&!anchor.is_null()&&GetWindowLongPtrW(anchor,GWL_EXSTYLE) as u32&WS_EX_TOPMOST!=0{SetWindowPos(h,anchor,0,0,0,0,flags|SWP_SHOWWINDOW);}
      }
   }}
   true
 }else{
   // Demote immediately once an application (including Manage) takes foreground.
   // An enabled invisible card is restored at the very back, not over the user.
   let was=DESKTOP_BAND.with(|b|b.replace(false));
   for (i,h) in wins.into_iter().enumerate(){if enabled[i]&&!h.is_null(){
      let top=GetWindowLongPtrW(h,GWL_EXSTYLE) as u32&WS_EX_TOPMOST!=0;
      if top{SetWindowPos(h,HWND_NOTOPMOST,0,0,0,0,flags);}
      if (initial||was||top||IsWindowVisible(h)==0)&&!hidden{SetWindowPos(h,HWND_BOTTOM,0,0,0,0,flags|SWP_SHOWWINDOW);}
   }}
   false
 }
}
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK,SetWinEventHook,UnhookWinEvent};
use std::cell::Cell;
thread_local!{static QUEUED:Cell<bool>=const{Cell::new(false)};static RETRIES:Cell<u8>=const{Cell::new(0)};static DESKTOP_BAND:Cell<bool>=const{Cell::new(false)};static INITIAL_PLACEMENT:Cell<bool>=const{Cell::new(true)};static IN_EVENT:Cell<bool>=const{Cell::new(false)};}
unsafe extern "system" fn desktop_event(_:HWINEVENTHOOK,event:u32,hwnd:HWND,object:i32,child:i32,_:u32,_:u32){
 // Only observe foreground changes and visibility changes of our own cards.
 if object!=OBJID_WINDOW||child!=CHILDID_SELF as i32{return;}
 let target=S.with(|s|s.try_borrow_mut().ok().and_then(|s|if event==EVENT_SYSTEM_FOREGROUND||s.wins.contains(&hwnd){Some(s.wins[0])}else{None}));
 if let Some(h)=target{if !h.is_null(){
   if !IN_EVENT.with(|v|v.replace(true)){wake(h);IN_EVENT.with(|v|v.set(false));}
   else if !QUEUED.with(|q|q.replace(true)){if PostMessageW(h,WM_APP+4,0,0)==0{QUEUED.with(|q|q.set(false));}}
 }}
}
pub unsafe fn hook()->[HWINEVENTHOOK;3]{
 use windows_sys::Win32::System::Threading::GetCurrentProcessId;
 let pid=GetCurrentProcessId();
 [SetWinEventHook(EVENT_SYSTEM_FOREGROUND,EVENT_SYSTEM_FOREGROUND,null_mut(),Some(desktop_event),0,0,WINEVENT_OUTOFCONTEXT),
 SetWinEventHook(EVENT_SYSTEM_MINIMIZESTART,EVENT_SYSTEM_MINIMIZEEND,null_mut(),Some(desktop_event),pid,0,WINEVENT_OUTOFCONTEXT),
 SetWinEventHook(EVENT_OBJECT_HIDE,EVENT_OBJECT_HIDE,null_mut(),Some(desktop_event),pid,0,WINEVENT_OUTOFCONTEXT)]
}
pub unsafe fn unhook(hooks:[HWINEVENTHOOK;3]){for h in hooks{if !h.is_null(){UnhookWinEvent(h);}}}
pub unsafe fn wake(h:HWND){
 QUEUED.with(|q|q.set(false));
 if restore_desktop(){RETRIES.with(|r|r.set(30));SetTimer(h,8,16,None);}else{RETRIES.with(|r|r.set(0));KillTimer(h,8);}
}
pub unsafe fn retry(h:HWND){let n=RETRIES.with(|r|{let n=r.get();r.set(n.saturating_sub(1));n});if n==0||!restore_desktop()||n==1{KillTimer(h,8);}}
pub unsafe fn optimize_later(){let h=S.with_borrow(|s|s.wins[0]);if !h.is_null(){SetTimer(h,3,2000,None);}}
pub unsafe fn sync(){
 restore_desktop();
 let (wins,enabled,hidden,old)=S.with_borrow(|s|(s.wins,s.enabled,s.hidden,s.render_active));
 let active=std::array::from_fn(|i|enabled[i]&&!hidden&&visible(wins[i]));
 let (mt,mc,player)=S.with_borrow_mut(|s|{
    s.render_active=active;let mt=active[4]&&s.muse.can_animate();
    let mc=s.media_active!=active[3];let tc=s.muse_timer!=mt;s.muse_timer=mt;s.media_active=active[3];
    if mc&&!active[3]{s.song.cover=None;s.hover=Default::default();}
    if old[4]&&!active[4]{s.muse.release_canvas();}if old[5]&&!active[5]{s.dot.release_canvas();}
    (tc.then_some(mt),mc,s.player.clone())
 });
 if let Some(on)=mt{if on{SetTimer(wins[4],4,42,None);}else{KillTimer(wins[4],4);}}
 if mc{if let Some(tx)=player{let _=tx.send(media::Command::Active(active[3]));}if !active[3]{KillTimer(wins[3],6);}visualizer::sync(wins[3]);}
 for i in 0..COUNT{if old[i]&&!active[i]{glass::release(i);}else if !old[i]&&active[i]{InvalidateRect(wins[i],null(),0);}}
 if old.iter().any(|v|*v)&&!active.iter().any(|v|*v){glass::reset();draw::release_target();optimize_later();}
}
