use super::*;

use windows::{
    core::{w, Result},
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
        Dxgi::Common::*,
    },
};
fn color(n: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((n >> 16) & 255) as f32 / 255.,
        g: ((n >> 8) & 255) as f32 / 255.,
        b: (n & 255) as f32 / 255.,
        a,
    }
}
unsafe fn fonts(dw: &IDWriteFactory) -> Result<IDWriteFontCollection> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{Interface, PCWSTR};
    let factory: IDWriteFactory5 = dw.cast()?;
    let builder = factory.CreateFontSetBuilder()?;
    let exe = std::env::current_exe().map_err(|_| windows::core::Error::from_win32())?;
    let root = exe
        .ancestors()
        .skip(1)
        .take(3)
        .map(|p| p.join("design/fonts"))
        .find(|p| p.join("manrope.ttf").is_file())
        .ok_or_else(windows::core::Error::from_win32)?;
    for file in ["manrope.ttf", "notosanstc.ttf"] {
        let path: Vec<_> = root
            .join(file)
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect();
        builder.AddFontFile(&factory.CreateFontFileReference(PCWSTR(path.as_ptr()), None)?)?;
    }
    factory
        .CreateFontCollectionFromFontSet(&builder.CreateFontSet()?)?
        .cast()
}

thread_local!{static TARGET:RefCell<Option<ID2D1DCRenderTarget>>=const{RefCell::new(None)};}
pub fn release_target(){TARGET.with_borrow_mut(|v|*v=None);}
pub unsafe fn paint(h: HWND, i: usize, s: &State) -> Result<()> {
    thread_local! {static FACTORY: Result<ID2D1Factory>=unsafe{D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)};}
    let factory = FACTORY.with(Clone::clone)?;
    thread_local! {static WRITE: Result<IDWriteFactory>=unsafe{DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)};}
    let dw = WRITE.with(Clone::clone)?;
    let mut rc = std::mem::zeroed::<RECT>();
    GetClientRect(h, &mut rc);
    let p = surface::pad(h);
    if rc.right <= 2 * p || rc.bottom <= 2 * p {
        return Ok(());
    }
    let mut surface = surface::Surface::new(rc.right, rc.bottom, p)?;
    rc.right -= 2 * p;
    rc.bottom -= 2 * p;
    let dpi = rc.right as f32 * 96. / 340.;
    let rt = TARGET.with_borrow_mut(|target|->Result<ID2D1DCRenderTarget>{
        if let Some(rt)=target{return Ok(rt.clone());}
        let rt=factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
        r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
        dpiX: dpi,
        dpiY: dpi,
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        ..std::mem::zeroed()
        })?;
        *target=Some(rt.clone());Ok(rt)
    })?;
    rt.SetDpi(dpi,dpi);
    rt.BindDC(
        windows::Win32::Graphics::Gdi::HDC(surface.dc),
        &windows::Win32::Foundation::RECT {
            left: p,
            top: p,
            right: p + rc.right,
            bottom: p + rc.bottom,
        },
    )?;
    let bitmap = glass::with_frame(h, i, s.styles[i][1], s.light, s.styles[i][3], |pixels| {
        rt.CreateBitmap(
            D2D_SIZE_U {
                width: rc.right as _,
                height: rc.bottom as _,
            },
            Some(pixels.as_ptr().cast()),
            rc.right as u32 * 4,
            &D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: dpi,
                dpiY: dpi,
            },
        )
    })?;
    rt.BeginDraw();
    rt.DrawBitmap(
        &bitmap,
        None,
        1.,
        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
        None,
    );
    let point = |x, y| D2D_POINT_2F { x, y };
    let gradient = |end, colors: &[(f32, u32, f32)]| {
        let stops: Vec<_> = colors
            .iter()
            .map(|&(position, c, a)| D2D1_GRADIENT_STOP {
                position,
                color: color(c, a),
            })
            .collect();
        let palette =
            rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        rt.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: point(0., 0.),
                endPoint: end,
            },
            None,
            &palette,
        )
    };
    let sheen = gradient(
        point(166., 278.),
        if s.light { &[(0.,0xffffff,0.28),(0.5,0xe3f4f8,0.13),(1.,0xc7e9f2,0.12)] } else { &[
            (0., 0xd5faff, 0.26),
            (0.19, 0x93d8ff, 0.09),
            (0.48, 0x07121d, 0.04),
            (0.78, 0x051428, 0.11),
            (1., 0x96edff, 0.12),
        ] },
    )?;
    rt.FillRectangle(
        &D2D_RECT_F {
            left: 0.,
            top: 0.,
            right: 340.,
            bottom: rc.bottom as f32 * 96. / dpi,
        },
        &sheen,
    );
    let (white, pale, mint) = if s.light {
        (0x102438, 0x293f51, 0x005d59)
    } else {
        (0xf5faff, 0xe2eef9, 0xa8f0e2)
    };
    thread_local! {static FONTS:std::cell::OnceCell<Option<IDWriteFontCollection>>=const{std::cell::OnceCell::new()};}
    let collection = FONTS.with(|c| c.get_or_init(|| fonts(&dw).ok()).clone());
    let formats = RefCell::new(std::collections::HashMap::<(u32, bool), IDWriteTextFormat>::new());
    // Keep dense text runs in small batches on the off-screen DC. EndDraw
    // drains the software renderer's scratch space before the next group.
    // The layered window is still presented only once per complete frame.
    let runs = std::cell::Cell::new(0);
    let label = |x: f32, y: f32, size: f32, c: u32, txt: &str| -> Result<f32> {
        if runs.get() == 5 {
            rt.EndDraw(None, None)?;
            rt.BeginDraw();
            runs.set(0);
        }
        runs.set(runs.get() + 1);
        let key = (size.to_bits(), x < 0.);
        let cached = formats.borrow().get(&key).cloned();
        let fmt = if let Some(f) = cached {
            f
        } else {
            let f = dw.CreateTextFormat(
                match (collection.is_some(), size >= 24.) {
                    (true, true) => w!("Manrope"),
                    (true, false) => w!("Noto Sans TC"),
                    (false, true) => w!("Segoe UI"),
                    _ => w!("Microsoft JhengHei UI"),
                },
                collection.as_ref(),
                if size >= 24. {
                    DWRITE_FONT_WEIGHT_SEMI_BOLD
                } else {
                    DWRITE_FONT_WEIGHT_MEDIUM
                },
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("zh-TW"),
            )?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            formats.borrow_mut().insert(key, f.clone());
            f
        };
        let (left, right) = if x < 0. {
            fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            (-x - 44., -x + 44.)
        } else {
            (x, 335.)
        };
        let brush = rt.CreateSolidColorBrush(&color(c, 1.), None)?;
        rt.DrawText(
            &txt.encode_utf16().collect::<Vec<_>>(),
            &fmt,
            &D2D_RECT_F {
                left,
                top: y,
                right,
                bottom: rc.bottom as f32 * 96. / dpi,
            },
            &brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );
        if size == 74. {
            let layout =
                dw.CreateTextLayout(&txt.encode_utf16().collect::<Vec<_>>(), &fmt, 340., 140.)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            return Ok(metrics.width);
        }
        Ok(0.)
    };
    let accent = rt.CreateSolidColorBrush(&color(mint, 1.), None)?;
    if i == 7 {
        let air=&s.aqi;
        let foreground=air.report.as_ref().map(|r|&r.regions);
        let muted=if s.light{0x52636c}else{0x9eafb8};
        let border=rt.CreateSolidColorBrush(&color(white,0.10),None)?;
        label(22.,16.,20.,white,"台灣空氣品質")?;
        label(22.,42.,12.,pale,"各空品區最高測站 AQI")?;
        for (region,rings) in airmap::REGIONS.iter().enumerate(){
            let geom=factory.CreatePathGeometry()?;let sink=geom.Open()?;
            sink.SetFillMode(D2D1_FILL_MODE_ALTERNATE);
            for poly in *rings{if poly.len()<3{continue;}let pts:Vec<_>=poly.iter().map(|&(x,y)|point(x,y)).collect();sink.BeginFigure(pts[0],D2D1_FIGURE_BEGIN_FILLED);sink.AddLines(&pts[1..]);sink.EndFigure(D2D1_FIGURE_END_CLOSED);}
            sink.Close()?;
            let n=foreground.and_then(|v|v[region].as_ref()).map(|r|aqi::grade(r.aqi).0).unwrap_or(muted);
            let fill=rt.CreateSolidColorBrush(&color(n,if air.selected==region{0.95}else{0.67}),None)?;
            let outline=rt.CreateSolidColorBrush(&color(if air.selected==region{white}else if s.light{0xeaf0f2}else{0x243b43},if air.selected==region{0.9}else{0.55}),None)?;
            rt.FillGeometry(&geom,&fill,None);rt.DrawGeometry(&geom,&outline,if air.selected==region{1.4}else{0.6},None);
        }
        for (n,name) in aqi::NAMES.iter().enumerate(){
            let y=65.+n as f32*31.;
            let reading=foreground.and_then(|v|v[n].as_ref());
            let shade=reading.map(|r|aqi::grade(r.aqi).0).unwrap_or(muted);
            let dot=rt.CreateSolidColorBrush(&color(shade,1.),None)?;
            if air.selected==n{let highlight=rt.CreateSolidColorBrush(&color(white,0.11),None)?;rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT{rect:D2D_RECT_F{left:196.,top:y,right:321.,bottom:y+29.},radiusX:9.,radiusY:9.},&highlight);}
            rt.FillEllipse(&D2D1_ELLIPSE{point:point(207.,y+14.),radiusX:4.,radiusY:4.},&dot);
            label(219.,y+4.,13.,white,name)?;
            label(283.,y+3.,15.,white,&reading.map(|r|r.aqi.to_string()).unwrap_or("—".into()))?;
        }
        rt.DrawLine(point(22.,330.),point(318.,330.),&border,1.,None);
        let active=foreground.and_then(|v|v[air.selected].as_ref());
        let title=active.map(|r|format!("{} · {}站 · {}",aqi::NAMES[air.selected],r.site,aqi::grade(r.aqi).1)).unwrap_or_else(||format!("{} · 暫無資料",aqi::NAMES[air.selected]));
        label(22.,339.,14.,white,&title)?;
        let subtitle=if air.needs_key{"右鍵設定環境部 API 金鑰".into()}else{active.map(|r|format!("PM2.5  {} μg/m³",r.pm)).unwrap_or_else(||if air.error{"網路暫時無法更新".into()}else{"等待環境部資料…".into()})};
        label(22.,363.,12.,pale,&subtitle)?;
        let stamp=air.report.as_ref().map(|r|format!("{}  {}{}",aqi::SOURCE,r.stamp.get(5..16).unwrap_or(&r.stamp),if aqi::stale(r){" · 逾時"}else{""})).unwrap_or_else(||aqi::SOURCE.into());
        label(22.,386.,11.,pale,&stamp)?;
    } else if i == 2 {
        let stat=&s.stats;
        let rail=rt.CreateSolidColorBrush(&color(white,0.19),None)?;
        label(27.,9.,12.,pale,"CPU")?;
        label(56.,5.,20.,white,&format!("{:.0}%",stat.cpu))?;
        rt.DrawLine(point(27.,45.),point(105.,45.),&rail,3.,None);
        rt.DrawLine(point(27.,45.),point(27.+78.*stat.cpu.clamp(0.,100.)/100.,45.),&accent,3.,None);
        label(127.,9.,12.,pale,"RAM")?;
        label(159.,5.,20.,white,&format!("{:.0}%",stat.ram))?;
        label(127.,34.,12.,pale,&format!("{:.1}/{:.1} GB",stat.used,stat.total))?;
        label(244.,9.,12.,pale,"島")?;
        label(244.,29.,14.,mint,&format!("{:.1} MB",stat.private))?;
        for x in [116.,231.] {rt.DrawLine(point(x,13.),point(x,51.),&rail,1.,None);}
    } else if i == 6 {
        let stat=&s.stats;
        let rail=rt.CreateSolidColorBrush(&color(white,0.19),None)?;
        rt.DrawLine(point(170.,13.),point(170.,51.),&rail,1.,None);
        label(30.,7.,13.,pale,"↓ 下載")?;
        label(30.,27.,20.,white,&monitor::speed(stat.down))?;
        label(186.,7.,13.,pale,"↑ 上傳")?;
        label(186.,27.,20.,white,&monitor::speed(stat.up))?;
    } else if i == 3 {
        let song = &s.song;
        let active = !song.title.is_empty() || song.playing || song.len > 0;
        let ink = rt.CreateSolidColorBrush(&color(white, if active { 1. } else { 0.55 }), None)?;
        let rail = rt.CreateSolidColorBrush(&color(white, 0.20), None)?;
        let disk = |x, y, r, brush: &ID2D1SolidColorBrush| {
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: point(x, y),
                    radiusX: r,
                    radiusY: r,
                },
                brush,
            )
        };
        if let Some(pic) = &song.cover {
            let bmp = rt.CreateBitmap(
                D2D_SIZE_U {
                    width: pic.w,
                    height: pic.h,
                },
                Some(pic.bytes.as_ptr().cast()),
                pic.w * 4,
                &D2D1_BITMAP_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.,
                    dpiY: 96.,
                },
            )?;
            let span = pic.w.min(pic.h) as f32;
            let x = (pic.w as f32 - span) / 2.;
            let y = (pic.h as f32 - span) / 2.;
            let cover_rect=D2D_RECT_F{left:23.,top:22.,right:121.,bottom:120.};
            let mask=factory.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT{rect:cover_rect,radiusX:14.,radiusY:14.})?;
            let mask:ID2D1Geometry=windows::core::Interface::cast(&mask)?;
            let layer=rt.CreateLayer(None)?;
            let mut params=D2D1_LAYER_PARAMETERS{contentBounds:cover_rect,geometricMask:std::mem::ManuallyDrop::new(Some(mask)),maskAntialiasMode:D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,maskTransform:windows::Foundation::Numerics::Matrix3x2{M11:1.,M22:1.,..Default::default()},opacity:1.,opacityBrush:std::mem::ManuallyDrop::new(None),layerOptions:D2D1_LAYER_OPTIONS_NONE};
            rt.PushLayer(&params,&layer);
            rt.DrawBitmap(
                &bmp,
                Some(&cover_rect),
                1.,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                Some(&D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + span,
                    bottom: y + span,
                }),
            );
            rt.PopLayer();
            std::mem::ManuallyDrop::drop(&mut params.geometricMask);
        } else {
            let vinyl = rt.CreateSolidColorBrush(&color(0x102335, 0.68), None)?;
            disk(72., 71., 49., &vinyl);
            for r in [29., 35., 41., 47.] {
                rt.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: point(72., 71.),
                        radiusX: r,
                        radiusY: r,
                    },
                    &rail,
                    0.8,
                    None,
                );
            }
            disk(72., 71., 18., &accent);
            disk(72., 71., 4., &vinyl);
        }
        let shorten = |text: &str, limit: usize| {
            let mut n = 0;
            let mut result = String::new();
            for c in text.chars() {
                n += if c.is_ascii() { 1 } else { 2 };
                if n > limit {
                    result.push('…');
                    break;
                }
                result.push(c)
            }
            result
        };
        label(
            141.,
            21.,
            17.,
            white,
            &if song.unavailable {
                "媒體暫時無法使用".into()
            } else if !active {
                "尚未播放".into()
            } else {
                shorten(&song.title, 17)
            },
        )?;
        label(
            141.,
            52.,
            13.,
            pale,
            &if !song.feedback.is_empty() {
                song.feedback.into()
            } else if active {
                shorten(&song.artist, 23)
            } else {
                "等待系統媒體播放".into()
            },
        )?;
        let triangle = |x: f32, y: f32, sign: f32, r: f32| {
            for n in 0..=14 {
                let t = n as f32 / 14.;
                let at = x + sign * r * (t - 0.5);
                rt.DrawLine(
                    point(at, y - r * 0.6 * (1. - t)),
                    point(at, y + r * 0.6 * (1. - t)),
                    &ink,
                    1.6,
                    None,
                );
            }
        };
        for (x,d,n) in [(155.,-1.,0usize),(274.,1.,2usize)] {
            let level=s.hover.levels[n];
            if level>0. {
                let glow=rt.CreateSolidColorBrush(&color(mint,0.25*level),None)?;
                disk(x,100.,17.+5.*level,&glow);
            }
            triangle(x,100.,d,10.+1.2*level);
            rt.DrawLine(
                point(x + d * 7., 93.),
                point(x + d * 7., 107.),
                &ink,
                2.4,
                None,
            );
        }
        let hover=s.hover.levels[1];
        disk(215.,100.,20.+3.*hover,&rail);
        if hover>0. {
            let glow=rt.CreateSolidColorBrush(&color(mint,0.30*hover),None)?;
            disk(215.,100.,20.+3.*hover,&glow);
        }
        if song.playing {
            for x in [211., 219.] {
                rt.DrawLine(point(x, 92.), point(x, 108.), &ink, 4., None);
            }
        } else {
            triangle(217., 100., 1., 14.)
        }
        label(23., 136., 12., pale, &media::time(song.pos))?;
        label(
            207.,
            136.,
            12.,
            pale,
            &if song.len > 0 {
                media::time(song.len)
            } else {
                "–:––".into()
            },
        )?;
        rt.DrawLine(point(68.,146.),point(199.,146.),&rail,3.,None);
        if song.len > 0 {
            rt.DrawLine(
                point(68., 146.),
                point(68. + 131. * song.pos as f32 / song.len as f32, 146.),
                &accent,
                3.,
                None,
            );
        }
        // A rolling, real output-level waveform (not a frequency spectrum).
        for (n,level) in s.meter.history.iter().enumerate() {
            let x=263.+n as f32*7.;
            let height=2.+22.*level;
            rt.DrawLine(point(x,146.-height/2.),point(x,146.+height/2.),&accent,3.,None);
        }
    } else if i == 0 {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        label(
            24.,
            16.,
            16.,
            white,
            &format!(
                "{} 月 {} 日　星期{}",
                t.wMonth,
                t.wDay,
                "日一二三四五六"
                    .chars()
                    .nth(t.wDayOfWeek as usize)
                    .unwrap_or('日')
            ),
        )?;
        let clock = format!("{:02}:{:02}", t.wHour, t.wMinute);
        let width = label(20., 33., 74., white, &clock)?;
        label(30. + width, 84., 26., mint, &format!("{:02}", t.wSecond))?;
        label(
            24.,
            135.,
            14.,
            mint,
            &format!("{} 年  ·  本機時間", t.wYear),
        )?;
        for y in [143., 148.] {
            let wave = |x: f32| point(239. + x, y + 3.8 * (x * 0.153 + 1.1).sin());
            for n in 0..76 {
                rt.DrawLine(wave(n as f32), wave(n as f32 + 1.), &accent, 1.65, None);
            }
        }
        let arrow = if s.expanded[0] { -1. } else { 1. };
        for dx in [-5., 5.] {
            rt.DrawLine(
                point(303. + dx, 75. - arrow * 1.5),
                point(303., 75. + arrow * 2.),
                &accent,
                1.6,
                None,
            );
        }
        if s.expanded[0] {
            let days = calendar::month(t.wYear, t.wMonth);
            let today = days.get(t.wDay as usize - 1);
            let holiday = if s.light { 0x85350b } else { 0xffd5a5 };
            let rule = rt.CreateSolidColorBrush(&color(white, 0.17), None)?;
            for y in [169., 458.] {
                rt.DrawLine(point(24., y), point(316., y), &rule, 1., None);
            }
            label(
                23.,
                178.,
                17.,
                white,
                &format!("{} 年 {} 月", t.wYear, t.wMonth),
            )?;
            if let Some(d) = today {
                label(
                    -251.,
                    181.,
                    13.,
                    mint,
                    &format!("農曆 {}{}", d.month, d.lunar),
                )?;
            } else {
                label(200., 181., 13., pale, "農曆尚無資料")?;
            }
            let col = |n: usize| 41. + 43. * n as f32;
            for (n, title) in ["一", "二", "三", "四", "五", "六", "日"]
                .iter()
                .enumerate()
            {
                label(-col(n), 207., 12., if n >= 5 { mint } else { pale }, title)?;
            }
            let start = calendar::offset(t.wDay, t.wDayOfWeek);
            let len = calendar::days_in_month(t.wYear, t.wMonth);
            let step = 223. / ((start + len).div_ceil(7)) as f32;
            let highlight = rt.CreateSolidColorBrush(&color(mint, 0.95), None)?;
            for n in 0..len {
                let pos = start + n;
                let x = col(pos % 7);
                let y = 229. + step * (pos / 7) as f32 + (step - 37.) * 0.5;
                let current = n + 1 == t.wDay as usize;
                let d = days.get(n);
                let special = d.is_some_and(|d| !d.holiday.is_empty());
                let ink = if current {
                    if s.light {
                        0xffffff
                    } else {
                        0x103538
                    }
                } else if special {
                    holiday
                } else if pos % 7 >= 5 {
                    mint
                } else {
                    white
                };
                if current {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: x - 19.,
                                right: x + 19.,
                                top: y - 1.,
                                bottom: y + 35.,
                            },
                            radiusX: 11.,
                            radiusY: 11.,
                        },
                        &highlight,
                    );
                }
                label(-x, y - 1., 15., ink, &(n + 1).to_string())?;
                if let Some(d) = d {
                    let sub = if special {
                        d.holiday
                    } else if d.lunar == "初一" {
                        d.month
                    } else {
                        d.lunar
                    };
                    label(
                        -x,
                        y + 18.,
                        11.,
                        if current || special { ink } else { pale },
                        sub,
                    )?;
                }
            }
            if let Some(b) = today.and_then(|d| calendar::next(d.date)) {
                label(23., 468., 15., mint, &format!("{}連假", b.name))?;
                label(
                    23.,
                    491.,
                    13.,
                    pale,
                    &format!(
                        "{} 月 {} 日起　共 {} 天",
                        b.date / 100 % 100,
                        b.date % 100,
                        b.duration
                    ),
                )?;
                label(-265., 477., 17., white, &format!("還有 {} 天", b.remaining))?;
            } else {
                label(23., 480., 14., pale, "下一個連假尚無資料")?;
            }
            label(23., 517., 11., pale, "政府行政機關行事曆，民間企業可能不同")?;
        }
    } else {
        label(24., 16., 16., white, &location::name(s.city))?;
        if let Some(v) = &s.data {
            label(
                176.,
                18.,
                12.,
                if s.status == "更新" {
                    pale
                } else if s.light {
                    0x833408
                } else {
                    0xffda92
                },
                &format!("{}  臺灣時間 {}", v.stamp, s.status),
            )?;
            label(
                20.,
                36.,
                if v.temp.len() > 3 { 54. } else { 66. },
                white,
                &v.temp,
            )?;
            let (desc, feels) = v.desc.split_once("   ").unwrap_or((&v.desc, ""));
            label(224., 96., 14., pale, feels)?;
            let sky = rt.CreateSolidColorBrush(&color(white, 1.), None)?;
            let sun = rt.CreateSolidColorBrush(
                &color(if s.light { 0xea9420 } else { 0xffd791 }, 1.),
                None,
            )?;
            let disc = |x, y, r, brush: &ID2D1SolidColorBrush| {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: point(x, y),
                        radiusX: r,
                        radiusY: r,
                    },
                    brush,
                )
            };
            if v.code <= 2 {
                disc(267., 64., 15., &sun);
            }
            if v.code != 0 {
                disc(241., 76., 9., &sky);
                disc(254., 70., 13., &sky);
                disc(268., 77., 8., &sky);
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: 241.,
                        top: 76.,
                        right: 268.,
                        bottom: 85.,
                    },
                    &sky,
                );
            }
            if v.code >= 51 {
                for x in [244., 254., 264.] {
                    if matches!(v.code, 71..=77 | 85 | 86) {
                        disc(x, 91., 1.7, &sky)
                    } else {
                        rt.DrawLine(point(x, 88.), point(x - 2., 93.), &accent, 2., None);
                    }
                }
            }
            label(24., 135., 14., white, desc)?;
            label(110., 135., 14., pale, &v.range)?;
            label(235., 135., 14., mint, &v.rain)?;
            label(226.,116.,11.,pale,"Open-Meteo ↗")?;
        } else {
            label(
                24.,
                69.,
                19.,
                white,
                if s.status == "讀取中" {
                    "正在取得天氣…"
                } else {
                    "目前無法取得天氣"
                },
            )?;
            label(24., 135., 14., mint, "右鍵可選地點或重新整理")?;
        }
        let arrow = if s.expanded[1] { -1. } else { 1. };
        for dx in [-5., 5.] {
            rt.DrawLine(
                point(303. + dx, 75. - arrow * 1.5),
                point(303., 75. + arrow * 2.),
                &accent,
                1.6,
                None,
            );
        }
        if s.expanded[1] {
            let rule = rt.CreateSolidColorBrush(&color(white, 0.16), None)?;
            for y in [170., 320.] {
                rt.DrawLine(point(24., y), point(316., y), &rule, 1., None);
            }
            let caption = if s.status == "快取" {
                "上次預報"
            } else {
                "未來 6 小時"
            };
            label(24., 181., 15., mint, caption)?;
            label(220., 183., 12., pale, "溫度  /  降雨機率")?;
            label(24., 332., 15., mint, "未來 3 天")?;
            label(-213., 334., 12., pale, "低溫 – 高溫")?;
            label(-294., 334., 12., pale, "降雨")?;
            let empty = if s.status == "讀取中" {
                "正在取得預報…"
            } else {
                "暫無預報，請稍後重新整理"
            };
            let hours = s
                .data
                .as_ref()
                .map(|v| v.hours.as_slice())
                .unwrap_or_default();
            if hours.is_empty() {
                label(24., 242., 14., pale, empty)?;
            }
            for (n, item) in hours.iter().enumerate() {
                let x = 45. + n as f32 * 50.;
                let kind = match item.kind {
                    "晴時多雲" => "晴多雲",
                    k => k,
                };
                for (y, size, c, txt) in [
                    (211., 13., pale, item.when.as_str()),
                    (233., 12., white, kind),
                    (252., 20., white, item.temp.as_str()),
                    (284., 13., mint, item.rain.as_str()),
                ] {
                    label(-x, y, size, c, txt)?;
                }
            }
            let days = s
                .data
                .as_ref()
                .map(|v| v.days.as_slice())
                .unwrap_or_default();
            if days.is_empty() {
                label(24., 389., 14., pale, empty)?;
            }
            for (n, item) in days.iter().enumerate() {
                let y = 363. + n as f32 * 32.;
                label(24., y, 14., white, &item.when)?;
                label(88., y, 14., pale, item.kind)?;
                label(-213., y, 14., white, &item.temp)?;
                label(-294., y, 14., mint, &item.rain)?;
            }
        }
    }
    rt.EndDraw(None, None)?;
    surface.present(h, s.styles[i])
}
