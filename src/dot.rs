use super::*;
use std::path::PathBuf;
use windows_sys::Win32::UI::Controls::Dialogs::*;

const DOT_HOME: &str = "https://chatgpt.com/dots";

#[derive(Default)]
pub struct Dot {
    image: Option<media::Picture>,
    canvas: Option<(i32, i32, surface::Surface)>,
}
impl Dot {pub fn release_canvas(&mut self){self.canvas=None;}}
fn local_asset(name: &str) -> Option<PathBuf> {
    std::env::current_exe().ok()?.ancestors().skip(1).take(4)
        .map(|p| p.join("design").join(name)).find(|p| p.is_file())
}
fn original() -> Option<PathBuf> { local_asset("dot-avatar.png") }
fn valid_url(url: &str) -> bool {
    url.strip_prefix("https://chatgpt.com/dots?id=").is_some_and(|id|
        !id.is_empty() && id.len() <= 150 && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b,b'~'|b'-'|b'_')))
}
pub fn set_link(value:Option<&str>)->bool{let path=dir().join("dot-link");if let Some(v)=value{if !valid_url(v){return false;}fs::write(path,v).is_ok()}else{fs::remove_file(path).map(|_|true).unwrap_or_else(|e|e.kind()==std::io::ErrorKind::NotFound)}}
fn url() -> String {
    fs::read_to_string(dir().join("dot-link")).ok().or_else(||local_asset("dot-link.txt").and_then(|p| fs::read_to_string(p).ok()))
        .map(|s| s.trim().to_owned()).filter(|s| valid_url(s)).unwrap_or_else(|| DOT_HOME.into())
}
#[test]
fn dot_link_is_local_and_validated() {
    assert!(valid_url("https://chatgpt.com/dots?id=example~abc"));
    assert!(!valid_url("https://chatgpt.com/dots?id=example&next=https://other.example"));
    assert!(!valid_url("https://other.example/dots?id=example"));
}
impl Dot {
    pub fn load() -> Self {
        Self {
            image: muse::decode(&dir().join("dot-image"))
                .or_else(|| original().and_then(|p| muse::decode(&p))),
            canvas: None,
        }
    }
}
pub unsafe fn paint(h: HWND, s: &mut State) -> windows::core::Result<()> {
    let p = surface::pad(h);
    let mut rc = std::mem::zeroed();
    GetClientRect(h, &mut rc);
    let d = &mut s.dot;
    if d.canvas.as_ref().map(|(w,h,_)| (*w,*h)) != Some((rc.right,rc.bottom)) {
        d.canvas = Some((rc.right,rc.bottom,surface::Surface::new(rc.right,rc.bottom,p)?));
    }
    let canvas = &mut d.canvas.as_mut().unwrap().2;
    if let Some(img) = &d.image {
        canvas.picture_scaled(&img.bytes,img.w as usize,img.h as usize,0,84);
    } else {
        let mut fallback = vec![0u8; 4*48*48];
        for y in 0i32..48 { for x in 0i32..48 {
            if (x-24).pow(2)+(y-24).pow(2)<16*16 {
                let i=((y*48+x)*4) as usize;
                fallback[i..i+4].copy_from_slice(&[63,118,235,255]);
            }
        }}
        canvas.picture_scaled(&fallback,48,48,0,60);
    }
    canvas.avatar(h,5,s.styles[5],s.light)
}
pub unsafe fn launch(h: HWND) {
    if ShellExecuteW(h,w("open").as_ptr(),w(&url()).as_ptr(),null(),null(),SW_SHOWNORMAL) as usize <= 32 {
        MessageBoxW(h,w("無法開啟 Dot 請確認預設瀏覽器設定").as_ptr(),w("群島").as_ptr(),MB_OK);
    }
}
pub unsafe fn choose(h: HWND) {
    let mut file=[0u16;32768];
    let filter=w("頭像圖片 (*.png;*.webp;*.jpg)\0*.png;*.webp;*.jpg;*.jpeg\0");
    let title=w("選擇自己的 Dot 頭像");
    let mut opts=OPENFILENAMEW{
        lStructSize:std::mem::size_of::<OPENFILENAMEW>() as _,
        hwndOwner:h, lpstrFile:file.as_mut_ptr(),nMaxFile:file.len() as _,
        lpstrFilter:filter.as_ptr(),lpstrTitle:title.as_ptr(),
        Flags:OFN_NODEREFERENCELINKS|OFN_FILEMUSTEXIST|OFN_NOCHANGEDIR|OFN_PATHMUSTEXIST,
        ..std::mem::zeroed()
    };
    if GetOpenFileNameW(&mut opts)==0 { return; }
    let path=PathBuf::from(String::from_utf16_lossy(&file[..file.iter().position(|v| *v==0).unwrap_or(file.len())]));
    if let Some(pic)=muse::decode(&path) {
        if fs::copy(&path, dir().join("dot-image")).is_ok() {
            S.with_borrow_mut(|s|s.dot.image=Some(pic));
            InvalidateRect(h,null(),0);
            return;
        }
    }
    MessageBoxW(h,w("無法匯入這張頭像請確認圖片格式和大小").as_ptr(),w("群島").as_ptr(),MB_OK);
}
pub unsafe fn restore(h: HWND) {
    let pic=original().and_then(|p|muse::decode(&p));
    {
        match fs::remove_file(dir().join("dot-image")) {
            Ok(()) => (),
            Err(e) if e.kind()==std::io::ErrorKind::NotFound => (),
            Err(_) => {
                MessageBoxW(h,w("無法恢復頭像請檢查儲存權限").as_ptr(),w("群島").as_ptr(),MB_OK);
                return;
            }
        }
        S.with_borrow_mut(|s|s.dot.image=pic);
        InvalidateRect(h,null(),0);
    }
}
#[test]
#[ignore = "requires a locally supplied Dot avatar"]
fn local_avatar() {
    let p=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("design").join("dot-avatar.png");
    let pic=muse::decode(&p).expect("Dot avatar decodes");
    assert!(pic.w>0 && pic.h>0 && pic.bytes.len()==(pic.w*pic.h*4) as usize);
    assert!(pic.bytes.chunks_exact(4).any(|p|p[3]==0));
}
