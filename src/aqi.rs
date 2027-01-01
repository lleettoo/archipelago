use super::*;
use std::time::Instant;
pub const NAMES:[&str;8]=["北部","竹苗","中部","雲嘉南","高屏","宜蘭","花東","離島"];
pub const SOURCE:&str="環境部 · AQI";
#[derive(Clone,Debug)]
pub struct Reading{pub aqi:u16,pub site:String,pub pm:String}
#[derive(Clone,Debug)]
pub struct Report{pub stamp:String,pub regions:[Option<Reading>;8]}
#[derive(Default)]
pub struct Air{pub report:Option<Report>,pub selected:usize,pending:bool,last:Option<Instant>,pub error:bool,pub needs_key:bool}
static RESULT:Mutex<Option<Option<Report>>>=Mutex::new(None);
fn region(county:&str)->Option<usize>{Some(match county.replace('台',"臺").as_str(){
 "臺北市"|"新北市"|"基隆市"|"桃園市"=>0,
 "新竹市"|"新竹縣"|"苗栗縣"=>1,
 "臺中市"|"彰化縣"|"南投縣"=>2,
 "雲林縣"|"嘉義市"|"嘉義縣"|"臺南市"=>3,
 "高雄市"|"屏東縣"=>4,"宜蘭縣"=>5,"花蓮縣"|"臺東縣"=>6,
 "澎湖縣"|"金門縣"|"連江縣"=>7,_=>return None})}
pub fn parse(data:&[u8])->Option<Report>{
 let data:serde_json::Value=serde_json::from_slice(data).ok()?;
 let rows=data.as_array().or_else(||data["records"].as_array())?;
 let stamp=rows.iter().filter_map(|r|r["publishtime"].as_str()).filter(|s|s.len()>=13&&s.is_ascii()).max()?.to_string();
 let hour=stamp.get(..13)?;
 let mut regions:[Option<Reading>;8]=Default::default();
 for r in rows{
   if !r["publishtime"].as_str().is_some_and(|s|s.starts_with(hour)){continue;}
   let Some(i)=r["county"].as_str().and_then(region)else{continue;};
   let Some(aqi)=r["aqi"].as_str().and_then(|v|v.parse::<u16>().ok()).or_else(||r["aqi"].as_u64().and_then(|v|u16::try_from(v).ok()))else{continue;};
   if aqi>500{continue;} 
   if regions[i].as_ref().is_some_and(|old|old.aqi>=aqi){continue;}
   let site=r["sitename"].as_str().unwrap_or("測站").to_string();
   let pm=r["pm2.5"].as_str().filter(|v|v.parse::<f32>().is_ok()).unwrap_or("—").to_string();
   regions[i]=Some(Reading{aqi,site,pm});
 }
 if regions.iter().all(Option::is_none){return None;}Some(Report{stamp,regions})
}
pub fn grade(n:u16)->(u32,&'static str){match n{0..=50=>(0x55c98b,"良好"),51..=100=>(0xe4c84e,"普通"),101..=150=>(0xf39b4e,"敏感族群不健康"),151..=200=>(0xe96062,"不健康"),201..=300=>(0xa77bdf,"非常不健康"),_=>(0x9d465f,"危害")}}
fn ticks(s:&str)->Option<u64>{
 let parts:Vec<u16>=s.split(|c:char|!c.is_ascii_digit()).filter_map(|x|x.parse().ok()).collect();
 if parts.len()<4{return None;}
 let t=SYSTEMTIME{wYear:parts[0],wMonth:parts[1],wDay:parts[2],wHour:parts[3],wMinute:0,wSecond:0,wMilliseconds:0,wDayOfWeek:0};
 let mut f:FILETIME=unsafe{std::mem::zeroed()};
 if unsafe{windows_sys::Win32::System::Time::SystemTimeToFileTime(&t,&mut f)}==0{return None;}
 Some(((f.dwHighDateTime as u64)<<32)|f.dwLowDateTime as u64)
}
pub fn stale(report:&Report)->bool{
 let now=ticks(&forecast::taipei_hour()).unwrap_or(0);let then=ticks(&report.stamp).unwrap_or(0);
 then>now||now.saturating_sub(then)>2*3600*10_000_000
}
// Registered environment ministry key is user-local and DPAPI protected.
fn valid_key(k:&str)->bool{k.len()>=12&&k.len()<=128&&k.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_')}
fn crypt(bytes:&[u8],protect:bool)->Option<Vec<u8>>{
 use windows_sys::Win32::Security::Cryptography::*;
 if bytes.len()>65536{return None;}
 let input=CRYPT_INTEGER_BLOB{cbData:bytes.len()as u32,pbData:bytes.as_ptr()as *mut u8};let mut output:CRYPT_INTEGER_BLOB=unsafe{std::mem::zeroed()};
 let ok=unsafe{if protect{CryptProtectData(&input,null(),null(),null(),null(),CRYPTPROTECT_UI_FORBIDDEN,&mut output)}else{CryptUnprotectData(&input,null_mut(),null(),null(),null(),CRYPTPROTECT_UI_FORBIDDEN,&mut output)}};
 if ok==0||output.pbData.is_null(){return None;}
 let v=unsafe{std::slice::from_raw_parts(output.pbData,output.cbData as usize).to_vec()};
 unsafe{LocalFree(output.pbData.cast());}Some(v)
}
fn key()->Option<String>{
 let path=dir().join("aqi-key.bin");
 if let Some(key)=fs::read(&path).ok().and_then(|b|crypt(&b,false)).and_then(|b|String::from_utf8(b).ok()).filter(|s|valid_key(s)){return Some(key);}
 // One-time migration of development user's existing local setting. No key is included in release source.
 let old=dir().join("aqi-key");let k=fs::read_to_string(&old).ok()?.trim().to_owned();
 if !valid_key(&k){return None;}if let Some(b)=crypt(k.as_bytes(),true){if fs::write(&path,b).is_ok(){let _=fs::remove_file(old);}}Some(k)
}
pub unsafe fn set_key(value:Option<&str>)->bool{
 if S.with_borrow(|s|s.aqi.pending){return false;}
 let path=dir().join("aqi-key.bin");
 if let Some(k)=value{if !valid_key(k){return false;}let Some(b)=crypt(k.as_bytes(),true)else{return false;};if fs::write(path,b).is_err(){return false;}}else{if let Err(e)=fs::remove_file(path){if e.kind()!=std::io::ErrorKind::NotFound{return false;}}}
 let _=fs::remove_file(dir().join("aqi-key"));
 let h=S.with_borrow_mut(|s|{s.aqi.last=None;s.aqi.needs_key=value.is_none();s.aqi.error=false;s.wins[7]});
 if !h.is_null(){if value.is_some(){refresh(h);}else{KillTimer(h,7);}InvalidateRect(h,null(),0);}true
}
#[test]
fn local_key_validation(){assert!(valid_key("12345678-1234-1234-1234-123456789abc"));assert!(!valid_key("abc&limit=1"));assert!(!valid_key("short"));}
pub unsafe fn refresh(h:HWND){
 let credential=key();
 let go=S.with_borrow_mut(|s|{
  if !s.enabled[7]||s.aqi.pending{return false;}
  if s.hidden{SetTimer(h,7,60000,None);return false;}
  if s.aqi.report.is_none(){s.aqi.report=fs::read(dir().join("aqi.json")).ok().and_then(|v|parse(&v));}
  s.aqi.needs_key=credential.is_none();if credential.is_none(){KillTimer(h,7);InvalidateRect(h,null(),0);return false;}
  if s.aqi.last.is_some_and(|t|t.elapsed().as_secs()<600){return false;}
  s.aqi.pending=true;s.aqi.last=Some(Instant::now());true
 });
 if !go{return;}let Some(credential)=credential else{return;};InvalidateRect(h,null(),0);
 let hwnd=h as usize;
 std::thread::spawn(move||{
   let path=format!("/api/v2/aqx_p_432?api_key={credential}&format=JSON&limit=160&sort=ImportDate+desc");
   let report=unsafe{weather::fetch_url("data.moenv.gov.tw",&path,2*1024*1024)}.and_then(|data|{let v=parse(&data)?;let _=fs::write(dir().join("aqi.json"),data);Some(v)});
   *RESULT.lock().unwrap()=Some(report);unsafe{PostMessageW(hwnd as HWND,WM_APP+3,0,0);}
 });
}
pub unsafe fn received(h:HWND){
 let Some(report)=RESULT.lock().unwrap().take()else{return;};
 let ok=report.is_some();
 let enabled=S.with_borrow_mut(|s|{s.aqi.pending=false;s.aqi.error=!ok;if let Some(report)=report{s.aqi.report=Some(report);}s.enabled[7]});
 if enabled{SetTimer(h,7,if ok{3600000}else{600000},None);InvalidateRect(h,null(),0);}
}
fn inside(poly:&[(f32,f32)],p:(f32,f32))->bool{
 let mut hit=false;let mut j=poly.len()-1;
 for i in 0..poly.len(){let (ax,ay)=poly[i];let (bx,by)=poly[j];if (ay>p.1)!=(by>p.1)&&p.0<(bx-ax)*(p.1-ay)/(by-ay)+ax{hit=!hit;}j=i;}hit
}
pub unsafe fn click(h:HWND,x:i32,y:i32){
 let mut r=std::mem::zeroed();GetClientRect(h,&mut r);let pad=surface::pad(h);let k=340./(r.right-2*pad).max(1) as f32;
 let p=((x-pad)as f32*k,(y-pad)as f32*k);
 let i=if p.0>=198.&&p.0<=326.&&p.1>=65.&&p.1<65.+8.*31.{Some(((p.1-65.)/31.)as usize)}else{airmap::REGIONS.iter().position(|rings|rings.iter().any(|poly|inside(poly,p)))};
 if let Some(i)=i{S.with_borrow_mut(|s|s.aqi.selected=i);InvalidateRect(h,null(),0);}
}
#[test]
fn report_uses_latest_hour_and_worst_station(){
 let j=serde_json::json!([
 {"county":"台北市","aqi":"70","publishtime":"2027/01/01 08:00:00","sitename":"A","pm2.5":"12"},
 {"county":"新北市","aqi":"86","publishtime":"2027/01/01 08:00:00","sitename":"B"},
 {"county":"台北市","aqi":"200","publishtime":"2027/01/01 07:00:00","sitename":"old"},
 {"county":"臺南市","aqi":"","publishtime":"2027/01/01 08:00:00"}
 ]);let r=parse(j.to_string().as_bytes()).unwrap();assert_eq!(r.regions[0].as_ref().unwrap().aqi,86);assert!(r.regions[3].is_none());assert_eq!(grade(50).1,"良好");assert_eq!(grade(51).1,"普通");assert!(ticks(&r.stamp).is_some());
}
