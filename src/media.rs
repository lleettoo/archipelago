use super::*;
use std::sync::{
    mpsc::{self, Sender},
    Arc,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::{
    core::{Interface, Result},
    Graphics::Imaging::*,
    Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::*,
    Win32::System::WinRT::*,
};
pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub bytes: Vec<u8>,
}
impl Picture {
    pub fn decode(stream: &IRandomAccessStream, max: u32) -> Result<Self> {
        let decoder = BitmapDecoder::CreateAsync(stream)?.get()?;
        let (width, height) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
        if width == 0 || height == 0 || width as u64 * height as u64 > 16_000_000 {
            return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                0x80070057u32 as i32,
            )));
        }
        let ratio = (max as f64 / width.max(height) as f64).min(1.);
        let w = ((width as f64 * ratio).round() as u32).max(1);
        let h = ((height as f64 * ratio).round() as u32).max(1);
        let transform = BitmapTransform::new()?;
        transform.SetScaledWidth(w)?;
        transform.SetScaledHeight(h)?;
        let data = decoder
            .GetPixelDataTransformedAsync(
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Premultiplied,
                &transform,
                ExifOrientationMode::IgnoreExifOrientation,
                ColorManagementMode::DoNotColorManage,
            )?
            .get()?
            .DetachPixelData()?;
        Ok(Self {
            w,
            h,
            bytes: data.to_vec(),
        })
    }
    pub fn local(bytes: &[u8]) -> Result<Self> {
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream.GetOutputStreamAt(0)?)?;
        writer.WriteBytes(bytes)?;
        writer.StoreAsync()?.get()?;
        writer.DetachStream()?;
        Self::decode(&stream.cast()?, 256)
    }
}
#[derive(Default, Clone)]
pub struct Song {
    pub source: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub pos: u64,
    pub len: u64,
    pub cover: Option<Arc<Picture>>,
    pub unavailable: bool,
    pub feedback: &'static str,
}
pub fn time(sec: u64) -> String {
    format!("{}:{:02}", sec / 60, sec % 60)
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Previous,
    Toggle,
    Next,
    Refresh,
}
static SONG: Mutex<Option<Song>> = Mutex::new(None);
pub fn take() -> Option<Song> {
    SONG.lock().ok()?.take()
}
fn request(
    session: &windows::Media::Control::GlobalSystemMediaTransportControlsSession,
    action: Action,
) -> Result<bool> {
    let op = match action {
        Action::Previous => session.TrySkipPreviousAsync()?,
        Action::Next => session.TrySkipNextAsync()?,
        Action::Toggle => {
            if session.TryTogglePlayPauseAsync().and_then(|op| op.get()).unwrap_or(false) {
                return Ok(true);
            }
            if session.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing {
                session.TryPauseAsync()?
            } else {
                session.TryPlayAsync()?
            }
        }
        Action::Refresh => return Ok(true),
    };
    op.get()
}
fn hardware(action: Action) -> bool {
    let key = match action {
        Action::Previous => VK_MEDIA_PREV_TRACK,
        Action::Toggle => VK_MEDIA_PLAY_PAUSE,
        Action::Next => VK_MEDIA_NEXT_TRACK,
        Action::Refresh => return false,
    };
    unsafe {
        let mut down: INPUT = std::mem::zeroed();
        down.r#type = INPUT_KEYBOARD;
        down.Anonymous.ki.wVk = key;
        let mut up = down;
        up.Anonymous.ki.dwFlags = KEYEVENTF_KEYUP;
        SendInput(2, [down, up].as_ptr(), std::mem::size_of::<INPUT>() as i32) == 2
    }
}
fn same_target(expected: &str, actual: &str) -> bool {
    !expected.is_empty() && expected == actual
}
fn dispatch(
    action: Action,
    primary: impl FnOnce(Action) -> bool,
    fallback: impl FnOnce(Action) -> bool,
) -> bool {
    action == Action::Refresh || primary(action) || fallback(action)
}

fn read(manager: &Manager, old: &Song, action: Action) -> Result<Song> {
    let Ok(session) = manager.GetCurrentSession() else {
        return Ok(Song {
            feedback: if action == Action::Refresh { "" } else { "沒有可控制的播放器" },
            ..Default::default()
        });
    };
    let source = session.SourceAppUserModelId()?.to_string();
    let target_changed = action != Action::Refresh && !same_target(&old.source, &source);
    let accepted = !target_changed && dispatch(action, |a| request(&session, a).unwrap_or(false), |a| {
        // Never send global media keys if the active player changed while waiting for WinRT.
        manager.GetCurrentSession().and_then(|s| s.SourceAppUserModelId())
            .is_ok_and(|id| same_target(&source, &id.to_string())) && hardware(a)
    });
    if action != Action::Refresh {
        std::thread::sleep(Duration::from_millis(300));
    }
    let info = session.GetPlaybackInfo()?;
    let playing = info.PlaybackStatus()? == Status::Playing;
    let props = session.TryGetMediaPropertiesAsync()?.get()?;
    let title = props.Title()?.to_string();
    let artist = props.Artist()?.to_string();
    let mut song = Song {
        source,
        title,
        artist,
        playing,
        ..Default::default()
    };
    if let Ok(t) = session.GetTimelineProperties() {
        let start = t.StartTime()?.Duration;
        let len = t.EndTime()?.Duration.saturating_sub(start).max(0);
        let mut pos = t.Position()?.Duration.saturating_sub(start).max(0);
        if playing {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_micros() as i64
                * 10
                + 116444736000000000;
            let elapsed = now.saturating_sub(t.LastUpdatedTime()?.UniversalTime);
            let rate = info.PlaybackRate().and_then(|r| r.Value()).unwrap_or(1.);
            if (0..864000000000).contains(&elapsed) {
                pos = pos.saturating_add((elapsed as f64 * rate) as i64);
            }
        }
        song.len = len as u64 / 10000000;
        song.pos = pos.clamp(0, len) as u64 / 10000000;
    }
    song.cover = if song.source == old.source && song.title == old.title && song.artist == old.artist && old.cover.is_some() {
        old.cover.clone()
    } else {
        (|| -> Result<_> {
            let stream = props.Thumbnail()?.OpenReadAsync()?.get()?;
            Picture::decode(&stream.cast()?, 160)
        })()
        .ok()
        .map(Arc::new)
    };
    if target_changed {
        song.feedback = "播放器已變更 請再試一次";
    } else if action != Action::Refresh
        && (!accepted
            || match action {
                Action::Toggle => song.playing == old.playing,
                Action::Previous | Action::Next => {
                    song.title == old.title
                        && song.artist == old.artist
                        && song.pos >= old.pos.saturating_sub(1)
                }
                Action::Refresh => false,
            })
    {
        song.feedback = "播放器未回應操作";
    }
    Ok(song)
}
pub enum Command { Active(bool), Action(Action) }
pub fn start(hwnd: usize) -> Sender<Command> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
        let mut manager = None;
        let mut old = Song::default();
        let mut action = Action::Refresh;
        let mut active=false;
        loop {
            if !active {
                manager=None;old=Song::default();
                match rx.recv(){Ok(Command::Active(true))=>{active=true;action=Action::Refresh;},Ok(_)=>continue,Err(_)=>break}
            }
            if manager.is_none() {
                manager = Manager::RequestAsync().and_then(|a| a.get()).ok();
            }
            let next = manager
                .as_ref()
                .and_then(|m| read(m, &old, action).ok())
                .unwrap_or_else(|| {
                    manager = None;
                    Song {
                        unavailable: true,
                        feedback: if action == Action::Refresh { "" } else { "媒體控制暫時無法使用" },
                        ..Default::default()
                    }
                });
            let wait = if next.playing { 1 } else { 3 };
            if action != Action::Refresh
                || next.source != old.source
                || next.feedback != old.feedback
                || next.title != old.title
                || next.artist != old.artist
                || next.playing != old.playing
                || next.pos != old.pos
                || next.len != old.len
                || next.cover.is_some() != old.cover.is_some()
                || next.unavailable != old.unavailable
            {
                *SONG.lock().unwrap() = Some(next.clone());
                PostMessageW(hwnd as HWND, WM_APP + 1, 0, 0);
            }
            old = next;
            action = match rx.recv_timeout(Duration::from_secs(wait)) {
                Ok(Command::Action(cmd)) => cmd,
                Ok(Command::Active(v)) => {active=v;Action::Refresh},
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                _ => Action::Refresh,
            };
        }
    });
    tx
}
#[test]
fn display_time() {
    assert_eq!(time(185), "3:05");
}
pub unsafe fn hit(h: HWND, x: i32, y: i32) -> Option<Action> {
    let mut rc=std::mem::zeroed();
    GetClientRect(h,&mut rc);
    let p=surface::pad(h);
    let scale = 340. / (rc.right-2*p).max(1) as f32;
    let x = (x - p) as f32 * scale;
    let y = (y - p) as f32 * scale;
    button(x,y)
}
pub unsafe fn click(h: HWND,x:i32,y:i32) {
    let Some(cmd) = hit(h,x,y) else { return };
    S.with_borrow_mut(|s| {
        if let Some(tx) = &s.player {
            if tx.send(Command::Action(cmd)).is_ok() {
                s.song.feedback = match cmd {
                    Action::Toggle => "切換播放中…",
                    Action::Next => "下一首…",
                    _ => "上一首…",
                };
            } else {
                s.song.feedback = "媒體控制暫時無法使用";
            }
        } else {
            s.song.feedback = "沒有可控制的播放器";
        }
    });
    InvalidateRect(h, null(), 0);
}

fn button(x: f32, y: f32) -> Option<Action> {
    if !(75.0..=125.).contains(&y) {
        return None;
    }
    if (127.0..185.).contains(&x) {
        Some(Action::Previous)
    } else if (185.0..245.).contains(&x) {
        Some(Action::Toggle)
    } else if (245.0..304.).contains(&x) {
        Some(Action::Next)
    } else {
        None
    }
}
#[test]
fn controls() {
    for (x, a) in [
        (155., Action::Previous),
        (215., Action::Toggle),
        (274., Action::Next),
    ] {
        assert_eq!(button(x, 100.), Some(a));
        assert!(dispatch(a, |got| got == a, |_| panic!()));
        assert!(dispatch(a, |_| false, |got| got == a));
        assert!(!dispatch(a, |_| false, |_| false));
    }
    assert_eq!(button(215., 50.), None);
    assert!(dispatch(Action::Refresh, |_| panic!(), |_| panic!()));
    assert!(same_target("player-a", "player-a"));
    assert!(!same_target("player-a", "player-b"));
    assert!(!same_target("", ""));
}
#[test]
fn isolated_playback_commands() {
    use std::cell::Cell;
    let playing=Cell::new(true);
    let track=Cell::new(1i32);
    let primary=|action| { match action {
        Action::Toggle => playing.set(!playing.get()),
        Action::Previous => track.set(track.get()-1),
        Action::Next => track.set(track.get()+1),
        Action::Refresh => {},
    }; true };
    assert!(dispatch(button(215.,100.).unwrap(),primary,|_|panic!("No hardware key needed")));
    assert!(!playing.get());
    assert!(dispatch(button(274.,100.).unwrap(),primary,|_|panic!("No hardware key needed")));
    assert_eq!(track.get(),2);
    assert!(dispatch(button(155.,100.).unwrap(),primary,|_|panic!("No hardware key needed")));
    assert_eq!(track.get(),1);
    assert!(!dispatch(Action::Next,|_|false,|_|false));
}
