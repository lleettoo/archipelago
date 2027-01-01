use super::*;
use std::cell::Cell;
thread_local!{static SMALL:Cell<HICON>=const{Cell::new(null_mut())};static BIG:Cell<HICON>=const{Cell::new(null_mut())};}
pub unsafe fn icon(size:i32)->HICON {
    let store=if size<=16{&SMALL}else{&BIG};
    store.with(|slot| {
        if !slot.get().is_null(){return slot.get();}
        let path=std::env::current_exe().ok().and_then(|p|p.ancestors().skip(1).take(4).map(|p|p.join("design").join("icon-concepts").join("dao-icon-2.ico")).find(|p|p.is_file()));
        let mut h=null_mut();
        if let Some(p)=path {h=LoadImageW(null_mut(),w(&p.to_string_lossy()).as_ptr(),IMAGE_ICON,size,size,LR_LOADFROMFILE) as HICON;}
        if h.is_null(){h=LoadIconW(null_mut(),IDI_APPLICATION);}
        slot.set(h);h
    })
}
