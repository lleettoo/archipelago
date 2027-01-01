use super::*;
use std::path::{Path, PathBuf};
use windows_sys::Win32::UI::Controls::Dialogs::*;
#[derive(Default)]
pub struct Muse {
    pub clip: Clip,
    canvas: Option<(i32, i32, surface::Surface)>,
    pub image: Option<media::Picture>,
    pub target: Option<PathBuf>,
    pub step: u32,
    pub paused: bool,
    profile: Option<PathBuf>,
    states: [bool; 3],
}
pub(crate) fn decode(path: &Path) -> Option<media::Picture> {
    if fs::metadata(path).ok()?.len() > 12 * 1024 * 1024 {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    std::thread::spawn(move || unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(
            windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
        );
        media::Picture::local(&bytes).ok()
    })
    .join()
    .ok()?
}
impl Muse {
    pub fn release_canvas(&mut self){self.canvas=None;}
    pub fn can_animate(&self)->bool{!self.paused&&(self.states.iter().any(|available| *available)||self.image.is_some())}
    pub fn has_state(&self, mode: usize) -> bool { self.states[mode] }
    pub fn load() -> Self {
        let target = fs::read_to_string(dir().join("muse-target"))
            .ok()
            .map(PathBuf::from)
            .filter(|p| valid(p));
        let legacy = decode(&dir().join("muse-image"));
        let profile = if legacy.is_none() { muse_import::current() } else { None };
        let image = profile.as_deref().and_then(muse_import::avatar).or(legacy);
        let states = available_states(profile.as_deref());
        Self {
            clip: Clip {
                mode: if states[2] { 2 } else { 0 },
                ..Default::default()
            },
            canvas: None,
            target,
            image,
            paused: dir().join("muse-paused").exists(),
            profile,
            states,
            step: 0,
        }
    }
}
fn available_states(profile: Option<&Path>) -> [bool; 3] {
    let legacy = cache();
    let folder = profile.unwrap_or(&legacy);
    muse_import::CLIP_NAMES.map(|name| frame_count(&folder.join(name)).is_some())
}

pub fn use_import(profile: PathBuf, image: media::Picture) {
    let states = available_states(Some(&profile));
    S.with_borrow_mut(|s| {
        s.muse.clip = Clip::default();
        s.muse.image = Some(image);
        s.muse.profile = Some(profile);
        s.muse.states = states;
    });
    let _ = fs::remove_file(dir().join("muse-image"));
}
fn valid(p: &Path) -> bool {
    p.is_absolute()
        && p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| matches!(e.to_lowercase().as_str(), "exe" | "lnk"))
        && p.is_file()
}
pub unsafe fn choose(h: HWND, image: bool) {
    let mut file = [0u16; 32768];
    let filter = w(if image {
        "形象圖片 (*.png;*.webp;*.jpg)\0*.png;*.webp;*.jpg;*.jpeg\0"
    } else {
        "Muse 應用程式 (*.exe;*.lnk)\0*.exe;*.lnk\0"
    });
    let title = w(if image {
        "選擇自己的 Muse 形象"
    } else {
        "選擇受信任的 Muse 程式或捷徑"
    });
    let mut opts = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as _,
        hwndOwner: h,
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as _,
        lpstrFilter: filter.as_ptr(),
        lpstrTitle: title.as_ptr(),
        Flags: OFN_NODEREFERENCELINKS | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST,
        ..std::mem::zeroed()
    };
    if GetOpenFileNameW(&mut opts) == 0 {
        return;
    }
    let path = PathBuf::from(String::from_utf16_lossy(
        &file[..file.iter().position(|v| *v == 0).unwrap_or(file.len())],
    ));
    let ok = if image {
        if let Some(pic) = decode(&path) {
            if fs::copy(&path, dir().join("muse-image")).is_ok() {
                S.with_borrow_mut(|s| {
                    s.muse.image = Some(pic);
                    s.muse.profile = None;
                    s.muse.states = available_states(None);
                    s.muse.clip = Clip::default();
                });
                true
            } else {
                false
            }
        } else {
            false
        }
    } else if valid(&path)
        && fs::write(dir().join("muse-target"), path.to_string_lossy().as_bytes()).is_ok()
    {
        S.with_borrow_mut(|s| s.muse.target = Some(path));
        true
    } else {
        false
    };
    if !ok {
        MessageBoxW(
            h,
            w(if image {
                "無法讀取形象。請使用 12 MB、1600 萬像素以內的 PNG、JPG 或系統可解碼的 WebP。"
            } else {
                "請選擇已安裝的 Muse 程式或有效捷徑。"
            })
            .as_ptr(),
            w("Muse 形象島").as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
    }
    InvalidateRect(h, null(), 0);
}
pub unsafe fn pause(h: HWND) {
    let paused = S.with_borrow_mut(|s| {
        s.muse.paused = !s.muse.paused;
        s.muse.clip.file = None;
        s.muse.paused
    });
    if paused {
        let _ = fs::write(dir().join("muse-paused"), []);
    } else {
        let _ = fs::remove_file(dir().join("muse-paused"));
    }
    InvalidateRect(h, null(), 0);
}

use std::io::{Read, Seek, SeekFrom};
use muse_import::FRAME;
#[derive(Default)]
pub struct Clip {
    file: Option<fs::File>,
    mode: usize,
    index: usize,
    frames: usize,
    buf: Vec<u8>,
}
fn cache() -> PathBuf {
    #[cfg(test)]
    if let Some(root) = option_env!("CARGO_MANIFEST_DIR") {
        return PathBuf::from(root).join("avatar-cache");
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| {
            p.ancestors()
                .skip(1)
                .take(3)
                .map(|p| p.join("avatar-cache"))
                .find(|p| p.join("manifest.json").is_file())
        })
        .unwrap_or_else(|| dir().join("avatar-cache"))
}
fn url() -> String {
    let meta: serde_json::Value = fs::read(cache().join("manifest.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    match meta["launch"]["url"].as_str() {
        Some(v @ ("https://muse.ai" | "https://muse.ai/")) => v.to_owned(),
        _ => "https://muse.ai".into(),
    }
}
fn find(root: &Path, depth: u8) -> Option<PathBuf> {
    if depth == 0 {
        return None;
    }
    let mut sub = vec![];
    for item in fs::read_dir(root).ok()?.flatten() {
        let path = item.path();
        let Ok(kind) = item.file_type() else { continue };
        if kind.is_dir() {
            sub.push(path)
        } else if kind.is_file()
            && item
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case("Muse.lnk")
        {
            return Some(path);
        }
    }
    sub.iter().find_map(|p| find(p, depth - 1))
}
unsafe fn detect() -> Option<PathBuf> {
    for id in [CSIDL_PROGRAMS, CSIDL_COMMON_PROGRAMS] {
        let mut path = [0u16; 260];
        if SHGetFolderPathW(null_mut(), id as _, null_mut(), 0, path.as_mut_ptr()) == 0 {
            let root = PathBuf::from(String::from_utf16_lossy(
                &path[..path.iter().position(|v| *v == 0).unwrap_or(path.len())],
            ));
            if let Some(p) = find(&root, 5) {
                return Some(p);
            }
        }
    }
    None
}
fn resolve(
    custom: Option<PathBuf>,
    detect: impl FnOnce() -> Option<PathBuf>,
    mut open: impl FnMut(&str) -> bool,
) -> bool {
    if let Some(p) = custom {
        if open(&p.to_string_lossy()) {
            return true;
        }
    }
    if let Some(p) = detect() {
        if open(&p.to_string_lossy()) {
            return true;
        }
    }
    open(&url())
}
pub unsafe fn launch(h: HWND) {
    let custom = S
        .with_borrow(|s| s.muse.target.clone())
        .filter(|p| valid(p));
    if !resolve(
        custom,
        || detect(),
        |path| {
            ShellExecuteW(
                h,
                w("open").as_ptr(),
                w(path).as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            ) as usize
                > 32
        },
    ) {
        MessageBoxW(
            h,
            w("啟動失敗，請檢查 Muse 捷徑與預設瀏覽器。").as_ptr(),
            w("Muse").as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
    }
}
pub fn state(mode: usize) {
    let legacy = S.with_borrow_mut(|s| {
        s.muse.clip = Clip {
            mode,
            ..Default::default()
        };
        s.muse.paused = false;
        let legacy = s.muse.profile.is_none();
        if legacy { s.muse.image = None; }
        legacy
    });
    let _ = fs::remove_file(dir().join("muse-paused"));
    if legacy { let _ = fs::remove_file(dir().join("muse-image")); }
    unsafe { performance::optimize_later(); }
}
fn frame_count(path: &Path) -> Option<usize> {
    let len = fs::metadata(path).ok()?.len();
    (len > 0 && len % FRAME as u64 == 0 && len <= (120 * FRAME) as u64)
        .then_some((len / FRAME as u64) as usize)
}
impl Clip {
    fn next_from(&mut self, folder: &Path, paused: bool) -> Option<&[u8]> {
        let mode = if paused { 3 } else { self.mode };
        if self.file.is_none() || self.index >= self.frames {
            if !paused && self.frames != 0 && self.index >= self.frames && self.mode == 2 {
                self.mode = 0;
                self.file = None;
                self.index = 0;
                self.frames = 0;
                return self.next_from(folder, paused);
            }
            let file = folder.join(
                [
                    "idle.pbgra",
                    "working.pbgra",
                    "waking.pbgra",
                    "avatar.pbgra",
                ][mode],
            );
            self.frames = frame_count(&file)?;
            self.file = fs::File::open(file).ok();
            self.buf.resize(FRAME, 0);
            self.index = 0;
        }
        let f = self.file.as_mut()?;
        if paused {
            f.seek(SeekFrom::Start(0)).ok()?;
        }
        f.read_exact(&mut self.buf).ok()?;
        self.index += 1;
        Some(&self.buf)
    }
    #[cfg(test)]
    fn next(&mut self, paused: bool) -> Option<&[u8]> { self.next_from(&cache(), paused) }
}
pub unsafe fn paint(h: HWND, s: &mut State) -> windows::core::Result<()> {
    let p = surface::pad(h);
    let mut rc = std::mem::zeroed();
    GetClientRect(h, &mut rc);
    let m = &mut s.muse;
    if m.canvas.as_ref().map(|(w, h, _)| (*w, *h)) != Some((rc.right, rc.bottom)) {
        m.canvas = Some((
            rc.right,
            rc.bottom,
            surface::Surface::new(rc.right, rc.bottom, p)?,
        ));
    }
    let canvas = &mut m.canvas.as_mut().unwrap().2;
    let legacy = m.profile.is_none();
    let use_clip = if legacy { m.image.is_none() } else { !m.paused };
    let clip = if use_clip && (m.states[m.clip.mode] || (legacy && m.paused)) {
        let folder = m.profile.clone().unwrap_or_else(cache);
        m.clip.next_from(&folder, m.paused)
    } else { None };
    if let Some(data) = clip {
        canvas.picture(data, 176, 176, 0);
    } else if let Some(img) = &m.image {
        let dy = if m.paused {
            0
        } else {
            (4. * (m.step as f32 * 0.056).sin()) as i32
        };
        canvas.picture(&img.bytes, img.w as usize, img.h as usize, dy);
    } else {
        // A visible import target for portable installs lacking the personal pack.
        let mut icon = vec![0; 64 * 64 * 4];
        for y in 0i32..64 {
            for x in 0i32..64 {
                if (x - 32).pow(2) + (y - 32).pow(2) < 16 * 16 {
                    let i = ((y * 64 + x) * 4) as usize;
                    let color = if ((x - 32).abs() < 2 && (y - 32).abs() < 9)
                        || ((x - 32).abs() < 9 && (y - 32).abs() < 2)
                    {
                        [38, 40, 18, 255]
                    } else {
                        [226, 240, 168, 255]
                    };
                    icon[i..i + 4].copy_from_slice(&color);
                }
            }
        }
        canvas.picture(&icon, 64, 64, 0);
    }
    canvas.avatar(h, 4, s.styles[4], s.light)
}
#[test]
fn precedence() {
    assert!(resolve(
        Some("custom.lnk".into()),
        || panic!(),
        |p| p == "custom.lnk"
    ));
    let mut seen = vec![];
    assert!(resolve(
        Some("custom.exe".into()),
        || Some("Muse.lnk".into()),
        |p| {
            seen.push(p.to_owned());
            p == "https://muse.ai"
        }
    ));
    assert_eq!(seen, ["custom.exe", "Muse.lnk", "https://muse.ai"]);
    assert!(resolve(
        None,
        || Some("Muse.lnk".into()),
        |p| p == "Muse.lnk"
    ));
    assert!(resolve(None, || None, |p| p == "https://muse.ai"));
}

#[test]
fn nested_shortcut() {
    let root = std::env::temp_dir().join(format!("dao-menu-{}", std::process::id()));
    let folder = root.join("Apps").join("Muse");
    fs::create_dir_all(&folder).unwrap();
    let unrelated = folder.join("Muse uninstall.lnk");
    let shortcut = folder.join("mUsE.LNK");
    fs::write(&unrelated, b"").unwrap();
    assert_eq!(find(&root, 5), None);
    fs::write(&shortcut, b"").unwrap();
    assert_eq!(find(&root, 5), Some(shortcut.clone()));
    fs::remove_file(shortcut).unwrap();
    fs::remove_file(unrelated).unwrap();
    fs::remove_dir(&folder).unwrap();
    fs::remove_dir(root.join("Apps")).unwrap();
    fs::remove_dir(root).unwrap();
}

#[test]
#[ignore = "requires a locally prepared personal avatar pack"]
fn personal_pack() {
    let mut clip = Clip {
        mode: 2,
        ..Default::default()
    };
    for _ in 0..120 {
        let frame = clip.next(false).unwrap();
        assert_eq!(frame.len(), FRAME);
        assert!(frame
            .chunks_exact(4)
            .all(|p| p[..3].iter().all(|v| *v <= p[3])));
    }
    assert_eq!(clip.mode, 2);
    let first = clip.next(false).unwrap().to_vec();
    assert_eq!(clip.mode, 0);
    for _ in 1..120 {
        clip.next(false).unwrap();
    }
    assert_eq!(clip.next(false).unwrap(), first);
    let mut working = Clip {
        mode: 1,
        ..Default::default()
    };
    assert_ne!(working.next(false).unwrap(), first);
    assert_eq!(Clip::default().next(true).unwrap().len(), FRAME);
}
