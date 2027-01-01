use super::*;
use serde_json::Value;
pub struct Period {
    pub when: String,
    pub kind: &'static str,
    pub temp: String,
    pub rain: String,
}
pub fn condition(code: u64) -> &'static str {
    match code {
        0 => "晴朗",
        1 => "晴時多雲",
        2 => "多雲",
        3 => "陰天",
        45 | 48 => "有霧",
        51..=57 => "毛毛雨",
        61..=67 => "有雨",
        71..=77 | 85 | 86 => "降雪",
        80..=82 => "陣雨",
        95..=99 => "雷雨",
        _ => "未知",
    }
}
pub fn taipei_hour() -> String {
    unsafe {
        let mut ft = std::mem::zeroed();
        GetSystemTimeAsFileTime(&mut ft);
        let ticks =
            ((ft.dwHighDateTime as u64) << 32 | ft.dwLowDateTime as u64) + 8 * 3600 * 10_000_000;
        let mut t = std::mem::zeroed();
        windows_sys::Win32::System::Time::FileTimeToSystemTime(
            &FILETIME {
                dwHighDateTime: (ticks >> 32) as u32,
                dwLowDateTime: ticks as u32,
            },
            &mut t,
        );
        format!(
            "{:04}-{:02}-{:02}T{:02}",
            t.wYear, t.wMonth, t.wDay, t.wHour
        )
    }
}
pub fn periods(v: &Value, hourly: bool, now: &str) -> Vec<Period> {
    let Some(times) = v["time"].as_array() else {
        return vec![];
    };
    let (len, count) = if hourly { (13, 6) } else { (10, 3) };
    times
        .iter()
        .enumerate()
        .filter_map(|(i, date)| {
            let time = date.as_str()?.get(..len)?;
            if time <= now.get(..len)? {
                return None;
            }
            let when = if hourly {
                format!("{}時", time.get(11..13)?)
            } else {
                time.get(5..10)?.replace('-', "/")
            };
            let kind = condition(v["weather_code"][i].as_u64().unwrap_or(999));
            let value = |key: &str, suffix: &str| {
                v[key][i]
                    .as_f64()
                    .map(|n| format!("{n:.0}{suffix}"))
                    .unwrap_or_else(|| "—".into())
            };
            Some(Period {
                when,
                kind,
                temp: if hourly {
                    value("temperature_2m", "°")
                } else {
                    format!(
                        "{} – {}",
                        value("temperature_2m_min", "°"),
                        value("temperature_2m_max", "°")
                    )
                },
                rain: value(
                    if hourly {
                        "precipitation_probability"
                    } else {
                        "precipitation_probability_max"
                    },
                    "%",
                ),
            })
        })
        .take(count)
        .collect()
}
pub const HEIGHT: i32 = 476;
fn fit(y: i32, height: i32, top: i32, bottom: i32) -> i32 {
    y.min(bottom - height).max(top)
}
pub unsafe fn toggle(h: HWND) {
    let mut r = std::mem::zeroed();
    GetWindowRect(h, &mut r);
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as _,
        ..std::mem::zeroed()
    };
    GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info);
    let pad = surface::pad(h);
    let width = r.right - r.left;
    let area = info.rcWork;
    let i = S.with_borrow(|s| s.index(h));
    let (expand, shift, city, stale) = S.with_borrow(|s| {
        (
            !s.expanded[i],
            s.shift[i],
            s.city,
            s.data.as_ref().is_some_and(|v| v.hour != taipei_hour()),
        )
    });
    let height = ((width - 2 * pad)
        * (if !expand {
            176
        } else if i == 0 {
            crate::calendar::HEIGHT
        } else {
            HEIGHT
        })
        + 170)
        / 340;
    let y = fit(r.top + pad + shift, height, area.top, area.bottom) - pad;
    S.with_borrow_mut(|s| {
        s.expanded[i] = expand;
        s.shift[i] = if expand { r.top - y } else { 0 };
    });
    SetWindowPos(
        h,
        HWND_TOP,
        r.left,
        y,
        width,
        height + 2 * pad,
        SWP_NOACTIVATE,
    );
    InvalidateRect(h, null(), 0);
    if i == 1 && expand && stale {
        refresh(city)
    }
}
#[derive(Clone, Copy)]
pub struct Press {
    origin: POINT,
    offset: POINT,
    moved: bool,
    dpi:u32,
}
pub unsafe fn down(h: HWND, b: isize) {
    let mut p = std::mem::zeroed();
    GetCursorPos(&mut p);
    let mut r = std::mem::zeroed();
    GetWindowRect(h, &mut r);
    SetCapture(h);
    S.with_borrow_mut(|s| {
        s.press = Some(Press {
            origin: p,
            offset: POINT {
                x: b as i16 as i32,
                y: (b >> 16) as i16 as i32,
            },
            moved: false,
            dpi:GetDpiForWindow(h),
        })
    });
}
pub unsafe fn motion(h: HWND) {
    if GetCapture() != h {
        return;
    }
    let mut p = std::mem::zeroed();
    GetCursorPos(&mut p);
    let drag = S.with_borrow_mut(|s| {
        let idx=s.index(h);let locked=s.locked[idx];
        let d = s.press.as_mut()?;
        if !d.moved
            && (p.x - d.origin.x).abs() < GetSystemMetrics(SM_CXDRAG).max(4)
            && (p.y - d.origin.y).abs() < GetSystemMetrics(SM_CYDRAG).max(4)
        {
            return None;
        }
        d.moved = true;
        if locked{return None;}
        s.shift[idx] = 0;
        Some(d.offset)
    });
    if let Some(offset) = drag {
        let (x,y)=layout::drag(h,p.x-offset.x,p.y-offset.y,p);
        SetWindowPos(
            h,
            HWND_TOP,
            x,
            y,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOSIZE,
        );
    }
}
pub fn dpi_changed(new_dpi:u32){
    S.with_borrow_mut(|s|{if let Some(d)=s.press.as_mut(){if d.dpi>0&&new_dpi>0{d.offset.x=d.offset.x*new_dpi as i32/d.dpi as i32;d.offset.y=d.offset.y*new_dpi as i32/d.dpi as i32;d.dpi=new_dpi;}}});
}
pub unsafe fn up(h: HWND) {
    let Some(press) = S.with_borrow_mut(|s| s.press.take()) else {
        return;
    };
    ReleaseCapture();
    if press.moved {
        save()
    } else {
        let i = S.with_borrow(|s| s.index(h));
        match i {
            0 => toggle(h),
            1 => {if weather::source_hit(h,press.offset.x,press.offset.y){weather::open_source(h);}else{toggle(h);}},
            3 => media::click(h, press.offset.x, press.offset.y),
            4 => muse::launch(h),
            5 => dot::launch(h),
            7 => aqi::click(h,press.offset.x,press.offset.y),
            _ => {}
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn across_midnight() {
        let h = serde_json::json!({"time":["2026-12-31T23:00","2027-01-01T00:00","2027-01-01T01:00","2027-01-01T02:00","2027-01-01T03:00","2027-01-01T04:00","2027-01-01T05:00","2027-01-01T06:00"],"temperature_2m":[0,15],"weather_code":[0,3],"precipitation_probability":[0,100]});
        let p = periods(&h, true, "2026-12-31T23");
        assert_eq!(p.len(), 6);
        assert_eq!(p[0].when, "00時");
        assert_eq!(p[0].kind, "陰天");
        assert_eq!(p[0].temp, "15°");
        assert_eq!(p[0].rain, "100%");
        assert_eq!(p[1].rain, "—");
        assert_eq!(p[5].when, "05時");
        let d = serde_json::json!({"time":["2026-12-31","2027-01-01","2027-01-02","2027-01-03","2027-01-04"]});
        let days = periods(&d, false, "2026-12-31T23");
        assert_eq!(days.len(), 3);
        assert_eq!(days[2].when, "01/03");
        assert!(periods(&d, false, "2027-02-01T00").is_empty());
    }
    #[test]
    fn bottom_edge() {
        let y = fit(850, HEIGHT, 0, 1040);
        assert_eq!(y + HEIGHT, 1040);
        assert_eq!(fit(y + (850 - y), 176, 0, 1040), 850);
    }
}
