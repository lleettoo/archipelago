use crate::{dir, media::Picture, muse, w};
use std::{
    ffi::OsString,
    fs,
    io::{self, Read, Seek, SeekFrom, Write},
    os::windows::{ffi::OsStringExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{atomic::{AtomicBool, Ordering}, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::InvalidateRect,
    UI::{Controls::Dialogs::*, WindowsAndMessaging::*},
};

pub const COMPLETE: u32 = WM_APP + 7;
pub const FRAME: usize = 176 * 176 * 4;
const MAX_FRAMES: usize = 120;
const SOURCE_NAMES: [&str; 4] = ["avatar.webp", "idle.webm", "working.webm", "waking.webm"];
pub const CLIP_NAMES: [&str; 3] = ["idle.pbgra", "working.pbgra", "waking.pbgra"];
static BUSY: AtomicBool = AtomicBool::new(false);
struct Prepared {
    profile: PathBuf,
    image: Picture,
}
static RESULT: Mutex<Option<Result<Prepared, &'static str>>> = Mutex::new(None);

fn root() -> PathBuf {
    dir().join("muse-import")
}

pub fn current() -> Option<PathBuf> {
    let root = root();
    let id = fs::read_to_string(root.join("current")).ok()?;
    if id.is_empty() || id.len() > 64 || !id.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
        return None;
    }
    let path = root.join(id);
    path.join(SOURCE_NAMES[0]).is_file().then_some(path)
}

pub fn avatar(profile: &Path) -> Option<Picture> {
    let path = profile.join("avatar.pbgra");
    if fs::metadata(&path).ok().is_some_and(|meta| meta.len() == FRAME as u64) {
        let bytes = fs::read(path).ok()?;
        if bytes.len() == FRAME { return Some(Picture { w: 176, h: 176, bytes }); }
    }
    muse::decode(&profile.join(SOURCE_NAMES[0]))
}

fn files_from_selection(file: &[u16]) -> Vec<PathBuf> {
    let mut segments = file.split(|n| *n == 0).take_while(|part| !part.is_empty());
    let Some(base) = segments.next().map(|part| PathBuf::from(OsString::from_wide(part))) else {
        return Vec::new();
    };
    let names: Vec<_> = segments.map(OsString::from_wide).collect();
    if names.is_empty() {
        vec![base]
    } else {
        names.into_iter().map(|name| base.join(name)).collect()
    }
}

fn classify(paths: Vec<PathBuf>) -> Result<[Option<PathBuf>; 4], &'static str> {
    let mut items: [Option<PathBuf>; 4] = Default::default();
    for path in paths {
        let name = path.file_name().and_then(|part| part.to_str()).unwrap_or_default();
        let Some(index) = SOURCE_NAMES.iter().position(|known| known.eq_ignore_ascii_case(name)) else {
            return Err("請選取 avatar.webp，以及同資料夾內有的 idle、working、waking.webm。");
        };
        if !path.is_absolute() || items[index].replace(path).is_some() {
            return Err("每種狀態只能選一個檔案，請重新選取。");
        }
    }
    if items[0].is_none() {
        return Err("請同時選取 avatar.webp。三個動畫檔都可以省略。");
    }
    Ok(items)
}

fn decoder() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let adjacent = exe.parent()?.join("ffmpeg.exe");
    if adjacent.is_file() {
        return Some(adjacent);
    }
    std::env::var_os("PATH").into_iter().flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
        .filter(|path| path.is_absolute())
        .map(|path| path.join("ffmpeg.exe"))
        .find(|path| path.is_file())
}

fn decode_clip(ffmpeg: &Path, source: &Path, output: &Path) -> io::Result<()> {
    for codec in ["libvpx-vp9", "libvpx"] {
        if decode_frames(ffmpeg, source, output, "matroska", codec, true)? {
            return premultiply(output);
        }
    }
    Err(io::Error::new(io::ErrorKind::InvalidData, "Cannot decode WebM video"))
}

fn decode_frames(ffmpeg: &Path, source: &Path, output: &Path, format: &str, codec: &str, animated: bool) -> io::Result<bool> {
    let geometry = "scale=176:176:force_original_aspect_ratio=decrease,format=bgra,pad=176:176:(ow-iw)/2:(oh-ih)/2:color=black@0";
    let filter = if animated { format!("fps=24,{geometry}") } else { geometry.to_owned() };
    let mut process = Command::new(ffmpeg)
        .args(["-nostdin", "-v", "error", "-y", "-protocol_whitelist", "file",
            "-f", format, "-threads", "2", "-c:v", codec, "-i"])
        .arg(source)
        .args(["-map", "0:v:0", "-an", "-sn", "-dn", "-filter_threads", "1", "-vf", &filter,
            "-frames:v", if animated { "120" } else { "1" }, "-pix_fmt", "bgra", "-f", "rawvideo"])
        .arg(output)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .creation_flags(0x0800_0000)
        .spawn()?;
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(status) = process.try_wait()? {
            return Ok(status.success());
        }
        if Instant::now() >= deadline {
            let _ = process.kill();
            let _ = process.wait();
            return Err(io::Error::new(io::ErrorKind::TimedOut, "Muse conversion timed out"));
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}
fn premultiply(path: &Path) -> io::Result<()> {
    let mut clip = fs::OpenOptions::new().read(true).write(true).open(path)?;
    let len = clip.metadata()?.len();
    if len == 0 || len % FRAME as u64 != 0 || len > (FRAME * MAX_FRAMES) as u64 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Invalid decoded frame count"));
    }
    let mut frame = vec![0; FRAME];
    for _ in 0..len / FRAME as u64 {
        clip.read_exact(&mut frame)?;
        for pixel in frame.chunks_exact_mut(4) {
            let alpha = u16::from(pixel[3]);
            for value in &mut pixel[..3] {
                *value = ((u16::from(*value) * alpha + 127) / 255) as u8;
            }
        }
        clip.seek(SeekFrom::Current(-(FRAME as i64)))?;
        clip.write_all(&frame)?;
    }
    Ok(())
}

fn remove_profile(path: &Path) {
    for name in CLIP_NAMES.into_iter().chain([SOURCE_NAMES[0], "avatar.pbgra", "input.webm"]) {
        let _ = fs::remove_file(path.join(name));
    }
    let _ = fs::remove_dir(path);
}

fn copy_bounded(from: &Path, to: &Path, max: u64) -> io::Result<()> {
    let input = fs::File::open(from)?;
    if !input.metadata()?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Expected a file"));
    }
    let len = io::copy(&mut input.take(max + 1), &mut fs::File::create(to)?)?;
    if len == 0 || len > max {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "File size exceeds the import limit"));
    }
    Ok(())
}

fn prepare(items: [Option<PathBuf>; 4], root: &Path, ffmpeg: Option<&Path>) -> Result<Prepared, &'static str> {
    if items[1..].iter().any(Option::is_some) && ffmpeg.is_none() {
        return Err("找不到 FFmpeg。請安裝支援 libvpx 的 FFmpeg，加入 PATH 後重開群島，或只匯入 avatar.webp。");
    }
    fs::create_dir_all(root).map_err(|_| "無法建立 Muse 的本機資料夾。")?;
    let id = format!("{}-{}", std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos());
    let profile = root.join(&id);
    fs::create_dir(&profile).map_err(|_| "無法建立本機匯入暫存。")?;
    let result = (|| {
        let avatar = profile.join(SOURCE_NAMES[0]);
        copy_bounded(items[0].as_deref().ok_or("缺少 avatar.webp。")?, &avatar, 12 * 1024 * 1024)
            .map_err(|_| "avatar.webp 無法讀取，或檔案超過 12 MB。")?;
        let raw_avatar = profile.join("avatar.pbgra");
        if let Some(decoder) = ffmpeg {
            if decode_frames(decoder, &avatar, &raw_avatar, "webp_pipe", "webp", false).unwrap_or(false) {
                if premultiply(&raw_avatar).is_err() { let _ = fs::remove_file(&raw_avatar); }
            } else {
                let _ = fs::remove_file(&raw_avatar);
            }
        }
        let image = self::avatar(&profile)
            .ok_or("avatar.webp 無法解碼。請檢查檔案、安裝 FFmpeg，或改用 PNG 靜態圖片。")?;
        for (source, name) in items[1..].iter().zip(CLIP_NAMES) {
            if let Some(source) = source {
                let local = profile.join("input.webm");
                copy_bounded(source, &local, 32 * 1024 * 1024)
                    .map_err(|_| "WebM 無法讀取，或單一檔案超過 32 MB。")?;
                decode_clip(ffmpeg.ok_or("找不到 FFmpeg。")?, &local, &profile.join(name))
                    .map_err(|_| "WebM 轉換失敗，請確認為 VP8 或 VP9 格式，單段最長匯入前 5 秒。")?;
                let _ = fs::remove_file(local);
            }
        }
        Ok(image)
    })();
    match result {
        Ok(image) => Ok(Prepared { profile, image }),
        Err(message) => {
            remove_profile(&profile);
            Err(message)
        }
    }
}

pub unsafe fn choose(h: HWND) {
    if BUSY.load(Ordering::Acquire) {
        alert(h, "正在匯入 Muse 形象，請稍候。", false);
        return;
    }
    let mut file = [0u16; 32768];
    let filter = w("Muse 圖片和動畫 (*.webp;*.webm)\0*.webp;*.webm\0");
    let title = w("選取 avatar.webp，並按住 Ctrl 多選有的動畫檔");
    let mut opts = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as _,
        hwndOwner: h,
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as _,
        lpstrFilter: filter.as_ptr(),
        lpstrTitle: title.as_ptr(),
        Flags: OFN_EXPLORER | OFN_ALLOWMULTISELECT | OFN_NODEREFERENCELINKS
            | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST,
        ..std::mem::zeroed()
    };
    if GetOpenFileNameW(&mut opts) == 0 {
        return;
    }
    let items = match classify(files_from_selection(&file)) {
        Ok(items) => items,
        Err(message) => { alert(h, message, false); return; }
    };
    BUSY.store(true, Ordering::Release);
    let window = h as usize;
    std::thread::spawn(move || {
        let result = prepare(items, &root(), decoder().as_deref());
        *RESULT.lock().unwrap() = Some(result);
        unsafe { PostMessageW(window as HWND, COMPLETE, 0, 0); }
    });
}

pub unsafe fn received(h: HWND) {
    let Some(result) = RESULT.lock().unwrap().take() else { return };
    BUSY.store(false, Ordering::Release);
    match result {
        Ok(Prepared { profile, image }) => {
            let old = current();
            let root = root();
            let pending = profile.with_extension("pending");
            let commit = fs::write(&pending, profile.file_name().unwrap().to_string_lossy().as_bytes())
                .and_then(|()| fs::rename(&pending, root.join("current")));
            if commit.is_err() {
                let _ = fs::remove_file(pending);
                remove_profile(&profile);
                alert(h, "無法儲存 Muse 形象設定，已保留原本的形象。", false);
                return;
            }
            muse::use_import(profile, image);
            if let Some(old) = old { remove_profile(&old); }
            InvalidateRect(h, std::ptr::null(), 0);
            crate::performance::optimize_later();
            alert(h, "Muse 形象已匯入。可在右鍵選單切換已匯入的動畫。", true);
        }
        Err(message) => alert(h, message, false),
    }
}

unsafe fn alert(h: HWND, message: &str, success: bool) {
    MessageBoxW(h, w(message).as_ptr(), w("Muse 形象島").as_ptr(),
        MB_OK | if success { MB_ICONINFORMATION } else { MB_ICONWARNING });
}

#[test]
fn import_accepts_missing_animations_but_requires_avatar() {
    let parts: Vec<u16> = "C:\\Muse\0avatar.webp\0WAKING.WEBM\0\0".encode_utf16().collect();
    let files = classify(files_from_selection(&parts)).unwrap();
    assert!(files[0].is_some() && files[3].is_some());
    assert!(files[1].is_none() && files[2].is_none());
    assert!(classify(vec![PathBuf::from("C:\\Muse\\idle.webm")]).is_err());
}

#[test]
#[ignore = "requires a locally supplied transparent avatar and FFmpeg"]
fn import_transparent_webm_without_other_states() {
    let fixtures = PathBuf::from(std::env::var_os("ARCHIPELAGO_MUSE_FIXTURES").unwrap());
    let ffmpeg = fixtures.join("ffmpeg.exe");
    let destination = std::env::temp_dir().join(format!("archipelago-muse-test-{}", std::process::id()));
    let items = classify(vec![fixtures.join("avatar.webp"), fixtures.join("idle.webm")]).unwrap();
    let result = prepare(items, &destination, Some(&ffmpeg)).unwrap();
    let frames = fs::read(result.profile.join("idle.pbgra")).unwrap();
    assert!(frames.len() >= FRAME && frames.len() <= FRAME * MAX_FRAMES);
    assert!(frames.chunks_exact(4).any(|p| p[3] == 0));
    assert!(frames.chunks_exact(4).any(|p| p[3] > 0));
    assert!(frames.chunks_exact(4).all(|p| p[..3].iter().all(|n| *n <= p[3])));
    assert!(!result.profile.join("working.pbgra").exists());
    assert!(!result.profile.join("waking.pbgra").exists());
    remove_profile(&result.profile);
    fs::remove_dir(destination).unwrap();
}
