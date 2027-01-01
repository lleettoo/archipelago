//! Publisher-pinned HTTPS update discovery and download. No installer is launched here.
use super::*;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::Security::Cryptography::*;

const FEED: Option<&str> = option_env!("ARCHIPELAGO_UPDATE_FEED");
const PUBLIC_KEY: Option<&str> = option_env!("ARCHIPELAGO_UPDATE_RSA_PUBLIC_HEX");
const MAX_MANIFEST: u64 = 64 * 1024;
const MAX_INSTALLER: u64 = 128 * 1024 * 1024;
const MAX_PAYLOAD: usize = 8 * 1024;
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug)]
pub struct Manifest {
    pub version: String,
    pub size: u64,
    url: String,
    digest: [u8;32],
    envelope: Vec<u8>,
}
#[derive(Debug)]
pub struct Downloaded {
    pub version: String,
    path: PathBuf,
    size: u64,
    digest: [u8;32],
}
pub struct VerifiedInstaller<'a> {
    path: &'a Path,
    // Keep write/delete sharing disabled until the caller starts the installer.
    _file: fs::File,
}
impl VerifiedInstaller<'_> {
    pub fn path(&self) -> &Path { self.path }
}
impl Downloaded {
    /// Recheck immediately before launch and hold a read-only handle that denies
    /// writes and deletion while the caller invokes Command::new(...).spawn().
    pub fn verified_for_launch(&self) -> Option<VerifiedInstaller<'_>> {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32=1;
        let mut file=fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(&self.path).ok()?;
        if digest_reader(&mut file,self.size).ok()!=Some(self.digest){return None;}
        Some(VerifiedInstaller{path:&self.path,_file:file})
    }
    /// Recheck for display/testing. Prefer verified_for_launch for execution.
    pub fn verified_path(&self) -> Option<&Path> {
        (file_digest(&self.path, self.size).ok() == Some(self.digest)).then_some(self.path.as_path())
    }
}
impl Drop for Downloaded {
    fn drop(&mut self) {
        // Remove only this worker-created file/directory. A running installer may
        // hold the file open; its cache can then be removed by the uninstaller.
        let _ = fs::remove_file(&self.path);
        if let Some(parent) = self.path.parent() { let _ = fs::remove_dir(parent); }
    }
}
#[derive(Debug)]
pub enum UpdateResult {
    NotConfigured,
    UpToDate,
    Available(Manifest),
    Downloaded(Downloaded),
    Failed(String),
}
static BUSY: AtomicBool = AtomicBool::new(false);
static RESULT: Mutex<Option<UpdateResult>> = Mutex::new(None);

pub fn configured() -> bool { config().is_some() }
pub fn take() -> Option<UpdateResult> { RESULT.lock().ok()?.take() }
pub fn check(hwnd: usize) -> bool { worker(hwnd, discover) }
pub fn download(hwnd: usize, manifest: Manifest) -> bool {
    worker(hwnd, move || match download_inner(&manifest) {
        Ok(v) => UpdateResult::Downloaded(v),
        Err(e) => UpdateResult::Failed(e),
    })
}
fn worker<F: FnOnce() -> UpdateResult + Send + 'static>(hwnd: usize, job: F) -> bool {
    let Ok(result) = RESULT.lock() else { return false; };
    if result.is_some() || BUSY.compare_exchange(false,true,Ordering::AcqRel,Ordering::Acquire).is_err() {
        return false;
    }
    drop(result);
    let status = std::thread::Builder::new().name("ArchipelagoUpdate".into()).spawn(move || {
        let update = job();
        if let Ok(mut result) = RESULT.lock() { *result = Some(update); }
        BUSY.store(false, Ordering::Release);
        unsafe { PostMessageW(hwnd as HWND, WM_APP + 5, 0, 0); }
    });
    if status.is_err() {
        if let Ok(mut result)=RESULT.lock() { *result=Some(UpdateResult::Failed("無法啟動背景更新檢查。".into())); }
        BUSY.store(false, Ordering::Release);
        unsafe { PostMessageW(hwnd as HWND, WM_APP + 5, 0, 0); }
    }
    true
}

fn hex_bytes(s: &str, max: usize) -> Option<Vec<u8>> {
    if !s.is_ascii() || s.len()%2!=0 || s.len()/2>max {return None;}
    (0..s.len()).step_by(2).map(|i|u8::from_str_radix(&s[i..i+2],16).ok()).collect()
}
fn hex_string(bytes: &[u8]) -> String { bytes.iter().map(|b|format!("{b:02x}")).collect() }

// No userinfo, fragments, redirects, escapes, IP literals or ambiguous paths.
// Direct static HTTPS URLs (443) keep the signed URL identical to the request.
fn https_parts(url: &str) -> Option<(&str,&str)> {
    if url.len()>2048 || !url.is_ascii() { return None; }
    let rest = url.strip_prefix("https://")?;
    let (host, _) = rest.split_once('/')?;
    let path = &rest[host.len()..];
    if host.len()>253 || !host.contains('.') || host.split('.').any(|l| {
        l.is_empty() || l.len()>63 || l.starts_with('-') || l.ends_with('-') ||
        !l.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c==b'-')
    }) || host.split('.').all(|l|l.bytes().all(|c|c.is_ascii_digit())) { return None; }
    if path.len()<2 || path[1..].split('/').any(|p|p.is_empty()||p=="."||p==".."||
        !p.bytes().all(|c|c.is_ascii_alphanumeric()||matches!(c,b'-'|b'_'|b'.'|b'~'))) {return None;}
    Some((host,path))
}

// Stable feed publishes x.y.z. The currently running build may be x.y.z-rc.N.
fn version(v: &str, stable_only: bool) -> Option<(u32,u32,u32,u8,u32)> {
    fn number(s: &str) -> Option<u32> {
        if s.is_empty() || s.len()>9 || (s.len()>1 && s.starts_with('0')) ||
            !s.bytes().all(|c|c.is_ascii_digit()) { return None; }
        s.parse().ok()
    }
    let (core, stage, rc) = if let Some((core, suffix))=v.split_once('-') {
        if stable_only { return None; }
        let rc=number(suffix.strip_prefix("rc.")?)?;
        (core,0,rc)
    } else { (v,1,0) };
    let mut fields=core.split('.');
    let x=number(fields.next()?)?;let y=number(fields.next()?)?;let z=number(fields.next()?)?;
    if fields.next().is_some() {return None;}
    Some((x,y,z,stage,rc))
}

fn public_blob_ok(b:&[u8])->bool {
    if b.len()<24 {return false;}
    let n=|i:usize|u32::from_le_bytes(b[i..i+4].try_into().unwrap());
    let magic=n(0);let bits=n(4);let e=n(8) as usize;let m=n(12) as usize;
    if magic!=BCRYPT_RSAPUBLIC_MAGIC || !(2048..=4096).contains(&bits) || bits%8!=0 ||
        m!=bits as usize/8 || !(1..=8).contains(&e) || n(16)!=0 || n(20)!=0 ||
        b.len()!=24+e+m { return false; }
    let exponent=b[24..24+e].iter().fold(0u64,|acc,&v| acc<<8 | v as u64);
    exponent>=3 && exponent%2==1 && b[24+e]&0x80!=0 && b[b.len()-1]&1!=0
}
fn config()->Option<(&'static str,Vec<u8>)> {
    let feed=FEED?;
    https_parts(feed)?;
    let blob=hex_bytes(PUBLIC_KEY?,1024)?;
    public_blob_ok(&blob).then_some((feed,blob))
}

struct Alg(BCRYPT_ALG_HANDLE);
impl Drop for Alg {fn drop(&mut self){unsafe{BCryptCloseAlgorithmProvider(self.0,0);}}}
impl Alg {
    fn open(id: windows_sys::core::PCWSTR)->Option<Self>{
        let mut h=null_mut();
        if unsafe{BCryptOpenAlgorithmProvider(&mut h,id,null(),0)}<0{return None;}
        Some(Self(h))
    }
}
struct Key(BCRYPT_KEY_HANDLE);
impl Drop for Key {fn drop(&mut self){unsafe{BCryptDestroyKey(self.0);}}}

struct Hash { handle:BCRYPT_HASH_HANDLE, _buffer:Vec<u8>, _alg:Alg }
impl Hash {
    fn new()->Option<Self>{
        let alg=Alg::open(BCRYPT_SHA256_ALGORITHM)?;
        let mut len=0u32;let mut got=0u32;
        if unsafe{BCryptGetProperty(alg.0,BCRYPT_OBJECT_LENGTH,(&mut len as *mut u32).cast(),4,&mut got,0)}<0 ||
            got!=4 || len>1024*1024 || len==0 {return None;}
        let mut buffer=vec![0u8;len as usize];let mut handle=null_mut();
        if unsafe{BCryptCreateHash(alg.0,&mut handle,buffer.as_mut_ptr(),len,null(),0,0)}<0 {return None;}
        Some(Self{handle,_buffer:buffer,_alg:alg})
    }
    fn update(&mut self,data:&[u8])->Option<()>{
        for block in data.chunks(64*1024){
            if unsafe{BCryptHashData(self.handle,block.as_ptr(),block.len() as u32,0)}<0{return None;}
        }
        Some(())
    }
    fn finish(self)->Option<[u8;32]> {
        let mut digest=[0;32];
        if unsafe{BCryptFinishHash(self.handle,digest.as_mut_ptr(),32,0)}<0{return None;}
        Some(digest)
    }
}
impl Drop for Hash {fn drop(&mut self){unsafe{BCryptDestroyHash(self.handle);}}}
fn digest(data:&[u8])->Option<[u8;32]>{let mut h=Hash::new()?;h.update(data)?;h.finish()}
fn verify_signature(blob:&[u8],payload:&[u8],sig:&[u8])->bool{
    if !public_blob_ok(blob) {return false;}
    let modulus=u32::from_le_bytes(blob[12..16].try_into().unwrap()) as usize;
    if sig.len()!=modulus{return false;}
    let Some(alg)=Alg::open(BCRYPT_RSA_ALGORITHM)else{return false;};
    let mut key=null_mut();
    if unsafe{BCryptImportKeyPair(alg.0,null_mut(),BCRYPT_RSAPUBLIC_BLOB,&mut key,blob.as_ptr(),blob.len() as u32,0)}<0{return false;}
    let key=Key(key);
    let Some(hash)=digest(payload)else{return false;};
    let pad=BCRYPT_PKCS1_PADDING_INFO{pszAlgId:BCRYPT_SHA256_ALGORITHM};
    unsafe{BCryptVerifySignature(key.0,(&pad as *const BCRYPT_PKCS1_PADDING_INFO).cast(),hash.as_ptr(),32,sig.as_ptr(),sig.len() as u32,BCRYPT_PAD_PKCS1)>=0}
}

#[derive(Debug)]
enum Discovery { Current, New(Manifest) }
fn validated_envelope(bytes:&[u8],key:&[u8],current:&str)->Result<Discovery,String>{
    let malformed=||"更新資料格式無效。".to_string();
    if bytes.len() as u64>MAX_MANIFEST{return Err(malformed());}
    let envelope:serde_json::Value=serde_json::from_slice(bytes).map_err(|_|malformed())?;
    if envelope.as_object().map(|o|o.len())!=Some(2){return Err(malformed());}
    let payload=envelope["payload"].as_str().ok_or_else(malformed)?;
    if payload.is_empty()||payload.len()>MAX_PAYLOAD{return Err(malformed());}
    let sig=hex_bytes(envelope["signature"].as_str().ok_or_else(malformed)?,512).ok_or_else(malformed)?;
    if !verify_signature(key,payload.as_bytes(),&sig){return Err("更新清單簽章驗證失敗；已停止更新。".into());}
    let v:serde_json::Value=serde_json::from_str(payload).map_err(|_|malformed())?;
    if v.as_object().map(|o|o.len())!=Some(8) || v["schema"].as_u64()!=Some(1) ||
        v["product"].as_str()!=Some("Archipelago") || v["arch"].as_str()!=Some("x64") ||
        v["channel"].as_str()!=Some("stable") {return Err(malformed());}
    let release=v["version"].as_str().ok_or_else(malformed)?;
    let release_ver=version(release,true).ok_or_else(malformed)?;
    let running_ver=version(current,false).ok_or_else(||"目前版本格式不受支援。".to_string())?;
    let url=v["url"].as_str().ok_or_else(malformed)?;
    if https_parts(url).is_none() || !url.ends_with(".exe") {return Err(malformed());}
    let size=v["size"].as_u64().filter(|n|*n>0&&*n<=MAX_INSTALLER).ok_or_else(malformed)?;
    let digest:[u8;32]=hex_bytes(v["sha256"].as_str().ok_or_else(malformed)?,32).ok_or_else(malformed)?.try_into().map_err(|_|malformed())?;
    if release_ver<running_ver{return Err("更新來源提供較舊版本；已拒絕降級。".into());}
    if release_ver==running_ver{return Ok(Discovery::Current);}
    Ok(Discovery::New(Manifest{version:release.into(),size,url:url.into(),digest,envelope:bytes.to_vec()}))
}

struct Http(*mut std::ffi::c_void);
impl Drop for Http {fn drop(&mut self){if !self.0.is_null(){unsafe{WinHttpCloseHandle(self.0);}}}}
impl Http {
    fn new(h:*mut std::ffi::c_void)->Result<Self,String>{
        if h.is_null(){Err("無法建立安全更新連線。".into())}else{Ok(Self(h))}
    }
    fn option(&self,id:u32,value:u32)->bool{
        unsafe{WinHttpSetOption(self.0,id,(&value as *const u32).cast(),4)!=0}
    }
}
fn http_read(url:&str,max:u64,mut sink:impl FnMut(&[u8])->Result<(),String>)->Result<u64,String>{
    let (host,path)=https_parts(url).ok_or_else(||"更新網址無效。".to_string())?;
    let fail=||"無法透過 HTTPS 取得更新資料。".to_string();
    unsafe {
        let session=Http::new(WinHttpOpen(w("ArchipelagoUpdate/1").as_ptr(),WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,null(),null(),0))?;
        if WinHttpSetTimeouts(session.0,5000,5000,8000,8000)==0{return Err(fail());}
        // Never allow SSL or TLS 1.0/1.1; Windows 10 without TLS1.3 may require the fallback.
        if !session.option(WINHTTP_OPTION_SECURE_PROTOCOLS,WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2|WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3)
            && !session.option(WINHTTP_OPTION_SECURE_PROTOCOLS,WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2){return Err(fail());}
        let connection=Http::new(WinHttpConnect(session.0,w(host).as_ptr(),443,0))?;
        let req=Http::new(WinHttpOpenRequest(connection.0,null(),w(path).as_ptr(),null(),null(),null(),WINHTTP_FLAG_SECURE))?;
        if !req.option(WINHTTP_OPTION_REDIRECT_POLICY,WINHTTP_OPTION_REDIRECT_POLICY_NEVER)
            || !req.option(WINHTTP_OPTION_DISABLE_FEATURE,WINHTTP_DISABLE_AUTHENTICATION|WINHTTP_DISABLE_COOKIES) {return Err(fail());}
        if WinHttpSendRequest(req.0,null(),0,null(),0,0,0)==0 || WinHttpReceiveResponse(req.0,null_mut())==0{return Err(fail());}
        let mut code=0u32;let mut len=4u32;
        if WinHttpQueryHeaders(req.0,WINHTTP_QUERY_STATUS_CODE|WINHTTP_QUERY_FLAG_NUMBER,null(),(&mut code as *mut u32).cast(),&mut len,null_mut())==0 || code!=200 {return Err("更新服務未回傳 HTTP 200（不接受轉址）。".into());}
        let start=Instant::now();
        let mut total=0u64;let mut block=[0u8;64*1024];
        loop {
            if start.elapsed()>Duration::from_secs(120){return Err("更新下載逾時。".into());}
            let mut n=0u32;
            if WinHttpReadData(req.0,block.as_mut_ptr().cast(),block.len() as u32,&mut n)==0{return Err(fail());}
            if n==0{break;}
            total=total.checked_add(n as u64).filter(|n|*n<=max).ok_or_else(||"更新資料超過已簽署的大小限制。".to_string())?;
            sink(&block[..n as usize])?;
        }
        Ok(total)
    }
}
fn discover()->UpdateResult {
    let Some((feed,key))=config()else{return UpdateResult::NotConfigured;};
    let mut bytes=Vec::new();
    if let Err(e)=http_read(feed,MAX_MANIFEST,|b|{bytes.extend_from_slice(b);Ok(())}){return UpdateResult::Failed(e);}
    match validated_envelope(&bytes,&key,CURRENT_VERSION){
        Ok(Discovery::Current)=>UpdateResult::UpToDate,
        Ok(Discovery::New(m))=>UpdateResult::Available(m),
        Err(e)=>UpdateResult::Failed(e),
    }
}
fn file_digest(path:&Path,size:u64)->Result<[u8;32],String>{
    let fail=||"無法讀取或驗證更新安裝檔。".to_string();
    let mut file=fs::File::open(path).map_err(|_|fail())?;
    digest_reader(&mut file,size)
}
fn digest_reader(file:&mut fs::File,size:u64)->Result<[u8;32],String>{
    let fail=||"無法讀取或驗證更新安裝檔。".to_string();
    if file.metadata().map_err(|_|fail())?.len()!=size{return Err("安裝檔大小不符。".into());}
    let mut hash=Hash::new().ok_or_else(fail)?;
    let mut buf=[0u8;64*1024];let mut total=0;
    loop{
        let n=file.read(&mut buf).map_err(|_|fail())?;
        if n==0{break;}
        total+=n as u64;if total>size{return Err("安裝檔大小不符。".into());}
        hash.update(&buf[..n]).ok_or_else(fail)?;
    }
    if total!=size{return Err("安裝檔大小不符。".into());}
    hash.finish().ok_or_else(fail)
}
fn download_inner(manifest:&Manifest)->Result<Downloaded,String>{
    // Re-verify the signature/expiry by version, not caller-supplied public fields.
    let (_,key)=config().ok_or_else(||"尚未設定正式更新來源。".to_string())?;
    let Discovery::New(verified)=validated_envelope(&manifest.envelope,&key,CURRENT_VERSION)? else{
        return Err("目前已是最新版本。".into());
    };
    let fail=||"無法儲存更新安裝檔。".to_string();
    let base=dir().join("updates");fs::create_dir_all(&base).map_err(|_|fail())?;
    let mut id=[0u8;16];
    if unsafe{BCryptGenRandom(null_mut(),id.as_mut_ptr(),16,BCRYPT_USE_SYSTEM_PREFERRED_RNG)}<0{return Err(fail());}
    let folder=base.join(hex_string(&id));fs::create_dir(&folder).map_err(|_|fail())?;
    let path=folder.join("Archipelago-Setup-x64.exe");
    let result=Downloaded{version:verified.version.clone(),path,size:verified.size,digest:verified.digest};
    let part=folder.join("installer.part");
    let mut file=fs::OpenOptions::new().write(true).create_new(true).open(&part).map_err(|_|fail())?;
    let outcome=(||{
        let total=http_read(&verified.url,verified.size,|b|file.write_all(b).map_err(|_|fail()))?;
        if total!=verified.size{return Err("安裝檔大小不符。".into());}
        file.sync_all().map_err(|_|fail())
    })();
    drop(file);
    if let Err(e)=outcome{let _=fs::remove_file(&part);return Err(e);}
    let actual=file_digest(&part,verified.size);
    if actual.ok()!=Some(verified.digest){let _=fs::remove_file(&part);return Err("安裝檔 SHA-256 驗證失敗；已停止更新。".into());}
    if fs::rename(&part,&result.path).is_err(){let _=fs::remove_file(&part);return Err(fail());}
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture()->(Alg,Key,Vec<u8>){
        let alg=Alg::open(BCRYPT_RSA_ALGORITHM).unwrap();
        let mut key=null_mut();
        assert!(unsafe{BCryptGenerateKeyPair(alg.0,&mut key,2048,0)}>=0);
        let key=Key(key);
        assert!(unsafe{BCryptFinalizeKeyPair(key.0,0)}>=0);
        let mut length=0;
        assert!(unsafe{BCryptExportKey(key.0,null_mut(),BCRYPT_RSAPUBLIC_BLOB,null_mut(),0,&mut length,0)}>=0);
        let mut public=vec![0u8;length as usize];
        assert!(unsafe{BCryptExportKey(key.0,null_mut(),BCRYPT_RSAPUBLIC_BLOB,public.as_mut_ptr(),length,&mut length,0)}>=0);
        public.truncate(length as usize);
        (alg,key,public)
    }
    fn envelope(key:&Key,payload:&str)->Vec<u8>{
        let hash=digest(payload.as_bytes()).unwrap();
        let pad=BCRYPT_PKCS1_PADDING_INFO{pszAlgId:BCRYPT_SHA256_ALGORITHM};
        let mut sig=[0u8;256];let mut length=0u32;
        assert!(unsafe{BCryptSignHash(key.0,(&pad as *const BCRYPT_PKCS1_PADDING_INFO).cast(),hash.as_ptr(),32,sig.as_mut_ptr(),256,&mut length,BCRYPT_PAD_PKCS1)}>=0);
        serde_json::to_vec(&serde_json::json!({"payload":payload,"signature":hex_string(&sig[..length as usize])})).unwrap()
    }
    #[test]fn known_hash_and_url_policy(){
        assert_eq!(hex_string(&digest(b"abc").unwrap()),"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert!(https_parts("https://release.example.org/stable/manifest.json").is_some());
        for v in ["http://release.example.org/a","https://u@release.example.org/a","https://release.example.org:443/a","https://release.example.org/a?x=1","https://release.example.org/a#x","https://release.example.org/%2e%2e/a","https://release.example.org/../a","https://127.0.0.1/a","https://release.example.org//a","https://release.example.org/a\\b"] {assert!(https_parts(v).is_none(),"{v}");}
        assert!(version("1.2.3-rc.2",false)<version("1.2.3",true));
        assert!(version("1.02.3",true).is_none());
    }
    #[test]fn signed_manifest_and_downgrade(){
        let (_alg,key,public)=fixture();
        let payload=serde_json::json!({"schema":1,"product":"Archipelago","channel":"stable","arch":"x64","version":"2.1.0","url":"https://release.example.org/Archipelago-Setup-x64.exe","size":3,"sha256":hex_string(&digest(b"abc").unwrap())});
        let signed=envelope(&key,&payload.to_string());
        assert!(matches!(validated_envelope(&signed,&public,"2.1.0-rc.1"),Ok(Discovery::New(_))));
        assert!(matches!(validated_envelope(&signed,&public,"2.1.0"),Ok(Discovery::Current)));
        assert!(validated_envelope(&signed,&public,"3.0.0").is_err());
        let mut changed:serde_json::Value=serde_json::from_slice(&signed).unwrap();
        changed["payload"]=serde_json::Value::String(payload.to_string().replace("2.1.0","9.9.9"));
        assert!(validated_envelope(&serde_json::to_vec(&changed).unwrap(),&public,"1.0.0").is_err());
        let mut invalid=payload.clone();invalid["url"]=serde_json::json!("http://release.example.org/a.exe");
        assert!(validated_envelope(&envelope(&key,&invalid.to_string()),&public,"1.0.0").is_err());
        let mut invalid_size=payload.clone();invalid_size["size"]=serde_json::json!(MAX_INSTALLER+1);
        assert!(validated_envelope(&envelope(&key,&invalid_size.to_string()),&public,"1.0.0").is_err());
        let (_other_alg,_other_key,other_public)=fixture();
        assert!(validated_envelope(&signed,&other_public,"1.0.0").is_err());
    }
    #[test]fn local_download_integrity(){
        let mut nonce=[0u8;8];
        assert!(unsafe{BCryptGenRandom(null_mut(),nonce.as_mut_ptr(),8,BCRYPT_USE_SYSTEM_PREFERRED_RNG)}>=0);
        let folder=std::env::temp_dir().join(format!("archipelago-integrity-{}",hex_string(&nonce)));
        fs::create_dir(&folder).unwrap();
        let file=folder.join("installer-fixture.bin");fs::write(&file,b"abc").unwrap();
        let d=Downloaded{version:"1.2.3".into(),path:file.clone(),size:3,digest:digest(b"abc").unwrap()};
        assert!(d.verified_path().is_some());
        {let guard=d.verified_for_launch().unwrap();assert_eq!(guard.path(),file.as_path());assert!(fs::write(&file,b"xyz").is_err());}
        fs::write(&file,b"xyz").unwrap();
        assert!(d.verified_path().is_none());
        drop(d);assert!(!folder.exists());
    }
}
