use super::*;
use std::cell::Cell;
use std::path::PathBuf;
use std::time::{SystemTime,UNIX_EPOCH};
use windows_sys::Win32::System::Registry::*;
pub const VERSION:&str=env!("CARGO_PKG_VERSION");
const RUN:&str="Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE:&str="Archipelago";
fn exe()->Option<PathBuf>{std::env::current_exe().ok().filter(|p|p.is_absolute())}
fn installed()->bool{
 let Some(root)=std::env::var_os("LOCALAPPDATA").map(PathBuf::from).map(|p|p.join("Programs").join("Archipelago"))else{return false;};
 exe().is_some_and(|p|p==root.join("Dao.exe")&&root.join(".archipelago-install").is_file())
}
fn startup_command(p:&std::path::Path)->Option<String>{
 let s=p.to_str()?;if !p.is_absolute()||s.contains('"'){return None;}Some(format!("\"{s}\""))
}
unsafe fn registry_value()->Option<String>{
 let k=w(RUN);let n=w(RUN_VALUE);let mut size=0u32;
 if RegGetValueW(HKEY_CURRENT_USER,k.as_ptr(),n.as_ptr(),RRF_RT_REG_SZ,null_mut(),null_mut(),&mut size)!=0||size==0||size>65536{return None;}
 let mut b=vec![0u16;(size as usize+1)/2];
 if RegGetValueW(HKEY_CURRENT_USER,k.as_ptr(),n.as_ptr(),RRF_RT_REG_SZ,null_mut(),b.as_mut_ptr().cast(),&mut size)!=0{return None;}
 Some(String::from_utf16_lossy(&b[..b.iter().position(|v|*v==0).unwrap_or(b.len())]))
}
unsafe fn this_startup()->bool{
 let own=exe().and_then(|p|startup_command(&p));registry_value().zip(own).is_some_and(|(a,b)|a.eq_ignore_ascii_case(&b))
}
pub unsafe fn startup_label()->&'static str{if this_startup(){"開機啟動：開"}else if registry_value().is_some(){"開機：其他版本"}else{"開機啟動：關"}}
pub unsafe fn toggle_startup(h:HWND){
 let Some(command)=exe().and_then(|p|startup_command(&p))else{return;};
 let enabled=this_startup();
 if !enabled&&MessageBoxW(h,w(if registry_value().is_some(){"另一份群島已設定開機啟動。是否改為本版本？"}else{"是否讓群島在每次登入 Windows 後自動啟動？可隨時關閉。"}).as_ptr(),w("群島 · 開機啟動").as_ptr(),MB_YESNO|MB_ICONQUESTION)!=IDYES{return;}
 let mut key=0 as HKEY;
 let rc=RegCreateKeyExW(HKEY_CURRENT_USER,w(RUN).as_ptr(),0,null(),0,KEY_SET_VALUE,null(),&mut key,null_mut());
 let ok=if rc==0{let n=w(RUN_VALUE);let result=if enabled{RegDeleteValueW(key,n.as_ptr())}else{let c=w(&command);RegSetValueExW(key,n.as_ptr(),0,REG_SZ,c.as_ptr().cast(),(c.len()*2)as u32)};RegCloseKey(key);result==0}else{false};
 if !ok{MessageBoxW(h,w("無法儲存開機啟動設定。").as_ptr(),w("群島").as_ptr(),MB_OK|MB_ICONWARNING);}
}
#[test]
fn startup_quotes_executable(){assert_eq!(startup_command(std::path::Path::new(r"C:\Users\User Name\Archipelago\Dao.exe")).as_deref(),Some(r#""C:\Users\User Name\Archipelago\Dao.exe""#));assert!(startup_command(std::path::Path::new("Dao.exe")).is_none());}
pub unsafe fn welcome(h:HWND,open_manager:bool){
 let txt="歡迎使用群島！\n\n① 掛件管理：右鍵任一掛件或點通知區的群島圖示，即可開關、調整尺寸和外觀。拖動可吸附，位置可鎖定。\n\n② Muse 頭像：右鍵 Muse 島 → 匯入自己的形象圖片…（PNG／JPG／WebP）。右鍵「指定點擊啟動程式或捷徑」可選擇 Muse 的 EXE 或 LNK。\n\n③ Dot 頭像：右鍵 Dot 島 → 匯入自己的 Dot 頭像…。右鍵「設定自己的 Dot 連結」可貼上你的 Dot 聊天連結。\n\n④ 空品島：右鍵設定環境部 API 金鑰（免費申請），或先關閉該島。\n\n開機啟動預設關閉，更新和個人設定均在管理中心。";
 MessageBoxW(h,w(txt).as_ptr(),w("群島 · 首次使用引導").as_ptr(),MB_OK|MB_ICONINFORMATION);
 let _=fs::write(dir().join("onboarding-v1"),b"1");
 if open_manager{manager::open(h);}
}
pub fn first_run()->bool{std::env::args_os().any(|a|a=="--onboarding")||(!dir().join("layout").exists()&&!dir().join("onboarding-v1").exists())}
#[derive(Default)]
struct UpdateUi{manual:bool,status:String,ready:Option<updater::Downloaded>,installer:Option<std::process::Child>}
thread_local!{static UPDATE:UI=RefCell::new(UpdateUi::default());}
type UI=RefCell<UpdateUi>;
fn auto()->bool{dir().join("update-auto").exists()}
pub fn auto_label()->&'static str{if !updater::configured(){"更新來源未設定"}else if auto(){"自動更新：開"}else{"自動更新：關"}}
pub fn status()->String{UPDATE.with_borrow(|u|if u.status.is_empty(){format!("v{VERSION} · {}",if updater::configured(){"簽章更新已準備"}else{"正式更新來源未設定"})}else{format!("v{VERSION} · {}",u.status)})}
pub fn update_ready()->bool{UPDATE.with_borrow(|u|u.ready.is_some())}
pub unsafe fn toggle_auto(h:HWND){
 if !updater::configured(){MessageBoxW(h,w("本候選版尚未設定正式 HTTPS 更新來源及發布者公鑰。啟用後才會自動檢查。").as_ptr(),w("群島 · 安全更新").as_ptr(),MB_OK);return;}
 if !installed(){MessageBoxW(h,w("自動更新只適用於已安裝版本。便攜版不會被自動覆蓋。").as_ptr(),w("群島").as_ptr(),MB_OK);return;}
 if auto(){let _=fs::remove_file(dir().join("update-auto"));}else if MessageBoxW(h,w("是否啟用每天自動檢查與下載已簽章的更新？安裝前仍會詢問，您可選擇稍後安裝。").as_ptr(),w("群島 · 自動更新").as_ptr(),MB_YESNO|MB_ICONQUESTION)==IDYES{
   let _=fs::write(dir().join("update-auto"),b"1");periodic(h);
 }
}
fn now()->u64{SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()}
unsafe fn begin_check(_h:HWND,manual:bool){
 let clock=S.with_borrow(|s|s.wins[0]);if clock.is_null(){return;}
 if updater::check(clock as usize){UPDATE.with_borrow_mut(|u|{u.status="檢查更新中…".into();u.manual=manual;});let _=fs::write(dir().join("update-last"),now().to_string());manager::refresh_if_open();}
}
pub unsafe fn periodic(h:HWND){
 if !installed()||!auto()||!updater::configured()||S.with_borrow(|s|s.hidden)||update_ready(){return;}
 let last=fs::read_to_string(dir().join("update-last")).ok().and_then(|s|s.parse::<u64>().ok()).unwrap_or(0);
 if now().saturating_sub(last)>=86400{begin_check(h,false);}
}
unsafe fn install(h:HWND){
 if !installed(){return;}
 if !update_ready(){return;}
 let running=UPDATE.with_borrow_mut(|u|{if let Some(c)=u.installer.as_mut(){match c.try_wait(){Ok(Some(_))=>{u.installer=None;false},_=>true}}else{false}});
 if running{MessageBoxW(h,w("更新安裝程式已開啟。").as_ptr(),w("群島").as_ptr(),MB_OK);return;}
 if MessageBoxW(h,w("更新發行者與檔案完整性已驗證。安裝前將再次驗證，並短暫關閉群島，保留您的設定。是否現在套用？").as_ptr(),w("群島 · 安全更新").as_ptr(),MB_YESNO|MB_ICONQUESTION)!=IDYES{return;}
 // Recheck and deny file modification/deletion through process creation.
 let launched=UPDATE.with_borrow(|u|{let d=u.ready.as_ref()?;let verified=d.verified_for_launch()?;std::process::Command::new(verified.path()).arg("--update").spawn().ok()});
 if let Some(child)=launched{UPDATE.with_borrow_mut(|u|{u.installer=Some(child);u.status="已開啟更新安裝程式".into();});}else{UPDATE.with_borrow_mut(|u|{u.ready=None;u.status="更新驗證或啟動失敗".into();});MessageBoxW(h,w("未能安全啟動安裝程式，未套用更新。請重新檢查。 ").as_ptr(),w("群島").as_ptr(),MB_OK|MB_ICONWARNING);}
}
pub unsafe fn check_now(h:HWND){
 if !updater::configured(){MessageBoxW(h,w("此版本尚未綁定正式簽章更新來源，沒有連線或下載任何更新。").as_ptr(),w("群島 · 安全更新").as_ptr(),MB_OK);return;}
 if update_ready(){install(h);return;}begin_check(h,true);
}
pub unsafe fn received(h:HWND){
 let Some(result)=updater::take()else{return;};
 let manual=UPDATE.with_borrow(|u|u.manual);
 let parent=S.with_borrow(|s|if s.manager.is_null(){h}else{s.manager});
 match result{
  updater::UpdateResult::NotConfigured=>UPDATE.with_borrow_mut(|u|u.status="正式更新來源未設定".into()),
  updater::UpdateResult::UpToDate=>{UPDATE.with_borrow_mut(|u|u.status="已是最新版本".into());if manual{MessageBoxW(parent,w("目前已是最新版本。").as_ptr(),w("群島").as_ptr(),MB_OK);}},
  updater::UpdateResult::Failed(_)=>{UPDATE.with_borrow_mut(|u|u.status="更新失敗或簽章不符".into());if manual{MessageBoxW(parent,w("無法安全取得更新。未執行任何未驗證的檔案，請稍後再試。").as_ptr(),w("群島").as_ptr(),MB_OK|MB_ICONWARNING);}},
  updater::UpdateResult::Available(m)=>{
     let version=m.version.clone();UPDATE.with_borrow_mut(|u|u.status=format!("發現已簽章版本 {version}"));
     let want=installed()&&((!manual&&auto())||(manual&&MessageBoxW(parent,w(&format!("發現已簽章版本 {version}，是否下載？")).as_ptr(),w("群島").as_ptr(),MB_YESNO|MB_ICONQUESTION)==IDYES));
     if want&&updater::download(h as usize,m){UPDATE.with_borrow_mut(|u|u.status="下載並驗證更新中…".into());}
  },
  updater::UpdateResult::Downloaded(d)=>{UPDATE.with_borrow_mut(|u|{u.status=format!("v{} 更新已驗證，等待安裝",d.version);u.ready=Some(d);});if manual{install(parent);}}
 }
 manager::refresh_if_open();
}
#[derive(Clone,Copy,PartialEq,Eq)]
enum Field{Air,Dot}
thread_local!{static FIELD:Cell<Field>=const{Cell::new(Field::Air)};static DIALOG:Cell<HWND>=const{Cell::new(null_mut())};}
pub fn dialog()->HWND{DIALOG.with(|v|v.get())}
pub unsafe fn register(){
 let cls=w("Dao.SetupInput");let wc=WNDCLASSW{lpfnWndProc:Some(input_proc),lpszClassName:cls.as_ptr(),hInstance:GetModuleHandleW(null()),hCursor:LoadCursorW(null_mut(),IDC_ARROW),hbrBackground:(COLOR_BTNFACE+1)as HBRUSH,..std::mem::zeroed()};
 RegisterClassW(&wc);
}
pub unsafe fn configure_air(h:HWND){open_input(h,Field::Air);}
pub unsafe fn configure_dot(h:HWND){open_input(h,Field::Dot);}
unsafe fn open_input(anchor:HWND,mode:Field){
 let prior=dialog();if !prior.is_null(){DestroyWindow(prior);}
 FIELD.with(|f|f.set(mode));
 let mon=MonitorFromWindow(anchor,MONITOR_DEFAULTTONEAREST);let Some(info)=layout::monitor_info(mon)else{return;};
 let dpi=layout::monitor_dpi(mon);let k=|v:i32|v*dpi as i32/96;let style=WS_CAPTION|WS_SYSMENU;let mut r=RECT{left:0,top:0,right:k(480),bottom:k(200)};AdjustWindowRectExForDpi(&mut r,style,0,WS_EX_TOOLWINDOW,dpi);
 let (ww,hh)=(r.right-r.left,r.bottom-r.top);let a=info.rcWork;
 let h=CreateWindowExW(WS_EX_TOOLWINDOW,w("Dao.SetupInput").as_ptr(),w(if mode==Field::Air{"群島 · 環境部 AQI 金鑰"}else{"群島 · Dot 捷徑"}).as_ptr(),style,a.left+(a.right-a.left-ww).max(0)/2,a.top+(a.bottom-a.top-hh).max(0)/2,ww,hh,null_mut(),null_mut(),GetModuleHandleW(null()),null());
 if !h.is_null(){ShowWindow(h,SW_SHOW);SetForegroundWindow(h);SetFocus(GetDlgItem(h,10));}
}
unsafe extern "system" fn input_proc(h:HWND,m:u32,a:usize,b:isize)->isize{
 let mode=FIELD.with(|v|v.get());match m{
 WM_CREATE=>{
   DIALOG.with(|v|v.set(h));let dpi=GetDpiForWindow(h)as i32;let k=|v:i32|v*dpi/96;
   let font=CreateFontW(-k(15),0,0,0,400,0,0,0,1,0,0,5,0,w("Microsoft JhengHei UI").as_ptr());SetWindowLongPtrW(h,GWLP_USERDATA,font as _);
   let child=|id:i32,cls:&str,txt:&str,x,y,ww,hh,style|{let c=CreateWindowExW(0,w(cls).as_ptr(),w(txt).as_ptr(),WS_CHILD|WS_VISIBLE|style,k(x),k(y),k(ww),k(hh),h,id as _,GetModuleHandleW(null()),null());SendMessageW(c,WM_SETFONT,font as _,1);c};
   child(1,"STATIC",if mode==Field::Air{"環境部免費會員 API 金鑰只儲存在此 Windows 帳戶。"}else{"貼上自己 Dot 聊天的完整 ChatGPT 連結。"},18,16,450,28,0);
   child(2,"STATIC",if mode==Field::Air{"已設定時可填入新金鑰或點清除；不會顯示既有值。"}else{"例如：https://chatgpt.com/dots?id=…（只接受 Dot 網址）"},18,45,450,26,0);
   let edit=child(10,"EDIT","",18,81,444,30,WS_TABSTOP|WS_BORDER|ES_AUTOHSCROLL as u32|if mode==Field::Air{ES_PASSWORD as u32}else{0});SendMessageW(edit,0xC5,256,0);
   child(11,"BUTTON",if mode==Field::Air{"申請免費金鑰"}else{"開啟 Dot"},18,128,135,34,WS_TABSTOP);
   child(12,"BUTTON","清除",166,128,90,34,WS_TABSTOP);
   child(13,"BUTTON","儲存",367,128,95,34,WS_TABSTOP|BS_DEFPUSHBUTTON as u32);
 },
 WM_COMMAND=>match a&65535{
   11=>{ShellExecuteW(h,w("open").as_ptr(),w(if mode==Field::Air{"https://data.moenv.gov.tw/api-term"}else{"https://chatgpt.com/dots"}).as_ptr(),null(),null(),SW_SHOWNORMAL);},
   12=>{if MessageBoxW(h,w("是否清除自訂設定？").as_ptr(),w("群島").as_ptr(),MB_YESNO|MB_ICONQUESTION)==IDYES{let ok=if mode==Field::Air{aqi::set_key(None)}else{dot::set_link(None)};if ok{DestroyWindow(h);}}},
   13=>{let mut buf=[0u16;257];let n=GetWindowTextW(GetDlgItem(h,10),buf.as_mut_ptr(),257);let value=String::from_utf16_lossy(&buf[..n.max(0)as usize]);let value=value.trim();let ok=if mode==Field::Air{aqi::set_key(Some(value))}else{dot::set_link(Some(value))};if ok{DestroyWindow(h);}else{MessageBoxW(h,w("格式不正確或無法儲存，請確認後重試。").as_ptr(),w("群島").as_ptr(),MB_OK|MB_ICONWARNING);}},
   _=>{}
 },
 WM_CLOSE=>{DestroyWindow(h);},
 WM_DESTROY=>{DIALOG.with(|v|v.set(null_mut()));DeleteObject(GetWindowLongPtrW(h,GWLP_USERDATA)as _);},
 _=>return DefWindowProcW(h,m,a,b)
 }0
}
