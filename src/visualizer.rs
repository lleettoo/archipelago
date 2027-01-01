use super::*;
use std::time::{Duration,Instant};
use windows::Win32::{
    Media::Audio::{eRender,eMultimedia,IMMDeviceEnumerator,MMDeviceEnumerator,Endpoints::IAudioMeterInformation},
    System::Com::{CoCreateInstance,CLSCTX_ALL},
};
#[derive(Default)]
pub struct Meter {
    endpoint: Option<IAudioMeterInformation>,
    last_probe: Option<Instant>,
    pub history:[f32;9],
    running:bool,
}
fn push(history:&mut [f32;9],peak:f32)->bool {
    let old=*history;
    history.rotate_left(1);
    history[8]=(peak.clamp(0.,1.).sqrt()*20.).round()/20.;
    old!=*history
}
impl Meter {
    fn sample(&mut self)->f32 {
        if self.last_probe.is_none_or(|t|t.elapsed()>=Duration::from_secs(5)) {
            self.last_probe=Some(Instant::now());
            self.endpoint=unsafe { (|| -> windows::core::Result<_> {
                let e: IMMDeviceEnumerator=CoCreateInstance(&MMDeviceEnumerator,None,CLSCTX_ALL)?;
                e.GetDefaultAudioEndpoint(eRender,eMultimedia)?.Activate(CLSCTX_ALL,None)
            })().ok() };
        }
        if let Some(e)=&self.endpoint {
            unsafe {e.GetPeakValue().unwrap_or(0.)}
        } else {0.}
    }
}
pub unsafe fn sync(h: HWND) {
    if h.is_null(){return;}
    let (active,changed,clear)=S.with_borrow_mut(|s| {
        let active=s.song.playing&&s.render_active[3];
        let changed=s.meter.running!=active;
        s.meter.running=active;
        let clear=!active&&s.meter.history.iter().any(|v|*v!=0.);
        if !active {s.meter.history=[0.;9];s.meter.endpoint=None;s.meter.last_probe=None;}
        (active,changed,clear)
    });
    if changed {
        if active {SetTimer(h,5,125,None);}else{KillTimer(h,5);}
    }
    if clear {InvalidateRect(h,null(),0);}
}
pub unsafe fn tick_meter(h: HWND) {
    let changed=S.with_borrow_mut(|s|{
        if !s.meter.running{return false;}
        let peak=s.meter.sample();
        push(&mut s.meter.history,peak)
    });
    if changed {InvalidateRect(h,null(),0);}
}
#[derive(Default)]
pub struct Hover {
    target: Option<usize>,
    pub levels:[f32;3],
}
impl Hover {
    fn tick(&mut self) -> (bool,bool) {
        let before=self.levels;
        for (i,v) in self.levels.iter_mut().enumerate() {
            if self.target==Some(i) {*v=(*v+0.25).min(1.);}else{*v=(*v-0.25).max(0.);}
        }
        let more=self.levels.iter().enumerate().any(|(i,v)|*v!=if self.target==Some(i){1.}else{0.});
        (before!=self.levels,more)
    }
}
pub unsafe fn mouse(h: HWND,b:isize) {
    let action=media::hit(h,b as i16 as i32,(b>>16) as i16 as i32);
    let next=match action {Some(media::Action::Previous)=>Some(0),Some(media::Action::Toggle)=>Some(1),Some(media::Action::Next)=>Some(2),_=>None};
    let mut track=TRACKMOUSEEVENT{cbSize:std::mem::size_of::<TRACKMOUSEEVENT>() as u32,dwFlags:TME_LEAVE,hwndTrack:h,dwHoverTime:0};
    TrackMouseEvent(&mut track);
    target(h,next);
}
unsafe fn target(h:HWND,next:Option<usize>) {
    if h.is_null(){return;}
    let changed=S.with_borrow_mut(|s| {
        if s.hover.target==next {false}else{s.hover.target=next;true}
    });
    if changed {SetTimer(h,6,40,None);}
}
pub unsafe fn leave(h: HWND){target(h,None);}
pub unsafe fn tick_hover(h:HWND) {
    let (draw,more)=S.with_borrow_mut(|s|s.hover.tick());
    if draw {InvalidateRect(h,null(),0);}
    if !more {KillTimer(h,6);}
}
#[test]
fn meter_and_hover() {
    let mut history=[0.;9];
    assert!(push(&mut history,0.25));assert_eq!(history[8],0.5);
    assert!(push(&mut history,1.));assert_eq!(history[7],0.5);assert_eq!(history[8],1.);
    let mut h=Hover::default();h.target=Some(1);
    for _ in 0..4 {h.tick();}
    assert_eq!(h.levels,[0.,1.,0.]);h.target=None;
    for _ in 0..4 {h.tick();}
    assert_eq!(h.levels,[0.;3]);
}
