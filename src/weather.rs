use super::*;
use windows_sys::Win32::Networking::WinHttp::*;
pub const PLACES: &[(&str, f32, f32)] = &[
    ("臺北市", 25.04, 121.56),
    ("新北市", 25.01, 121.46),
    ("基隆市", 25.13, 121.74),
    ("桃園市", 24.99, 121.30),
    ("新竹市", 24.81, 120.97),
    ("新竹縣", 24.83, 121.01),
    ("苗栗縣", 24.56, 120.82),
    ("臺中市", 24.16, 120.64),
    ("彰化縣", 24.08, 120.54),
    ("南投縣", 23.92, 120.68),
    ("雲林縣", 23.71, 120.54),
    ("嘉義市", 23.48, 120.45),
    ("嘉義縣", 23.46, 120.29),
    ("臺南市", 22.99, 120.19),
    ("高雄市", 22.62, 120.31),
    ("屏東縣", 22.67, 120.49),
    ("宜蘭縣", 24.75, 121.75),
    ("花蓮縣", 23.99, 121.61),
    ("臺東縣", 22.75, 121.15),
    ("澎湖縣", 23.57, 119.57),
    ("金門縣", 24.43, 118.32),
    ("連江縣", 26.16, 119.95),
];
pub fn matches(i: usize, q: &str) -> bool {
    PLACES[i].0.contains(&q.trim().replace('台', "臺"))
}
struct Handle(*mut std::ffi::c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}
unsafe fn fetch(i: usize) -> Option<Vec<u8>> {
    let (lat, lon) = location::coords(i);
    let path=format!("/v1/forecast?latitude={lat:.5}&longitude={lon:.5}&current=temperature_2m,apparent_temperature,weather_code&hourly=temperature_2m,weather_code,precipitation_probability&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max&timezone=Asia%2FTaipei&forecast_days=4");
    fetch_url("api.open-meteo.com",&path,65536)
}
pub unsafe fn fetch_url(host:&str,path:&str,max:usize)->Option<Vec<u8>> {
    let s = Handle(WinHttpOpen(
        w(concat!("Archipelago/",env!("CARGO_PKG_VERSION"))).as_ptr(),
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
        null(),
        null(),
        0,
    ));
    if s.0.is_null() {
        return None;
    }
    WinHttpSetTimeouts(s.0, 5000, 5000, 8000, 8000);
    let c = Handle(WinHttpConnect(
        s.0,
        w(host).as_ptr(),
        443,
        0,
    ));
    if c.0.is_null() {
        return None;
    }
    let r = Handle(WinHttpOpenRequest(
        c.0,
        null(),
        w(&path).as_ptr(),
        null(),
        null(),
        null(),
        WINHTTP_FLAG_SECURE,
    ));
    if r.0.is_null(){return None;}
    let policy=WINHTTP_OPTION_REDIRECT_POLICY_NEVER;let disable=WINHTTP_DISABLE_AUTHENTICATION|WINHTTP_DISABLE_COOKIES;
    if WinHttpSetOption(r.0,WINHTTP_OPTION_REDIRECT_POLICY,(&policy as *const u32).cast(),4)==0||WinHttpSetOption(r.0,WINHTTP_OPTION_DISABLE_FEATURE,(&disable as *const u32).cast(),4)==0{return None;}
    if WinHttpSendRequest(r.0, null(), 0, null(), 0, 0, 0) == 0
        || WinHttpReceiveResponse(r.0, null_mut()) == 0
    {
        return None;
    }
    let mut code=0u32;let mut size=4u32;
    if WinHttpQueryHeaders(r.0,WINHTTP_QUERY_STATUS_CODE|WINHTTP_QUERY_FLAG_NUMBER,null(),(&mut code as *mut u32).cast(),&mut size,null_mut())==0||code!=200{return None;}
    let mut data = vec![];
    loop {
        let mut buf = [0u8; 4096];
        let mut n = 0;
        if WinHttpReadData(r.0, buf.as_mut_ptr().cast(), 4096, &mut n) == 0 {
            return None;
        }
        if n == 0 {
            return Some(data);
        }
        data.extend_from_slice(&buf[..n as usize]);
        if data.len() > max {
            return None;
        }
    }
}
pub unsafe fn open_source(h:HWND){ShellExecuteW(h,w("open").as_ptr(),w("https://open-meteo.com/").as_ptr(),null(),null(),SW_SHOWNORMAL);}
pub unsafe fn source_hit(h:HWND,x:i32,y:i32)->bool{if !S.with_borrow(|s|s.data.is_some()){return false;}let mut r=std::mem::zeroed();GetClientRect(h,&mut r);let p=surface::pad(h);let k=340./(r.right-2*p).max(1)as f32;let (x,y)=((x-p)as f32*k,(y-p)as f32*k);(218.0..326.0).contains(&x)&&(110.0..133.0).contains(&y)}
pub struct Weather {
    pub hours: Vec<forecast::Period>,
    pub days: Vec<forecast::Period>,
    pub hour: String,
    pub temp: String,
    pub code: u64,
    pub rain: String,
    pub desc: String,
    pub range: String,
    pub stamp: String,
}
pub fn parse(data: &[u8]) -> Option<Weather> {
    let v: serde_json::Value = serde_json::from_slice(data).ok()?;
    let c = &v["current"];
    let d = &v["daily"];
    let label = forecast::condition(c["weather_code"].as_u64()?);
    let hour = forecast::taipei_hour();
    Some(Weather {
        hours: forecast::periods(&v["hourly"], true, &hour),
        days: forecast::periods(d, false, &hour),
        hour,
        code: c["weather_code"].as_u64()?,
        rain: format!(
            "降雨 {:.0}%",
            d["precipitation_probability_max"][0].as_f64()?
        ),
        temp: format!("{:.0}°", c["temperature_2m"].as_f64()?),
        desc: format!(
            "{}   體感 {:.0}°",
            label,
            c["apparent_temperature"].as_f64()?
        ),
        range: format!(
            "↑ {:.0}°    ↓ {:.0}°",
            d["temperature_2m_max"][0].as_f64()?,
            d["temperature_2m_min"][0].as_f64()?
        ),
        stamp: c["time"].as_str()?.get(5..16)?.replace('T', " "),
    })
}
pub fn cached(i: usize) -> Option<Weather> {
    parse(&fs::read(dir().join(format!("{i}.json"))).ok()?)
}
pub fn update(i: usize, h: usize) {
    std::thread::spawn(move || unsafe {
        let result = fetch(i).and_then(|b| {
            let data = parse(&b)?;
            let _ = fs::write(dir().join(format!("{i}.json")), b);
            Some(data)
        });
        RESULTS.lock().unwrap().push((i, result));
        PostMessageW(h as HWND, WM_APP, 0, 0);
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search() {
        assert_eq!(PLACES.len(), 22);
        assert!(matches(0, " 台北 "));
        assert!(!matches(0, "高雄"));
        assert!(matches(14, "高雄"));
    }
    #[test]
    fn invalid() {
        for b in ["", "{}", "null", r#"{"error":true}"#] {
            assert!(parse(b.as_bytes()).is_none());
        }
    }
    #[test]
    fn forecast() {
        let data=br#"{"current":{"time":"2027-01-01T00:15","temperature_2m":13.2,"apparent_temperature":12,"weather_code":3},"daily":{"temperature_2m_max":[17],"temperature_2m_min":[11],"precipitation_probability_max":[100]}}"#;
        let v = parse(data).unwrap();
        assert_eq!(v.temp, "13°");
        assert_eq!(v.stamp, "01-01 00:15");
        assert!(v.rain.ends_with("100%"));
        assert!(v.desc.contains("陰天"));
    }
}
