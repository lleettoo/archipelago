use super::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
type Pixel = [u8; 4];
#[derive(Clone)]
struct Paper {
    width: usize,
    height: usize,
    pixels: Vec<Pixel>,
}
#[derive(Default)]
struct Cache {
    paper: Option<Paper>,
    blur: [u8; COUNT],
    light: [bool; COUNT],
    shade: [u8; COUNT],
    frames: [Option<((i32, i32, i32, i32, i32, i32), Vec<Pixel>)>; COUNT],
}
thread_local! {static CACHE:RefCell<Cache>=RefCell::default();}
pub fn release(i:usize){CACHE.with_borrow_mut(|c|c.frames[i]=None);}
pub fn reset() {
    CACHE.with_borrow_mut(|c| *c = Cache::default())
}

// Decode only on wallpaper changes. Keep a reduced copy to bound idle memory.
unsafe fn load() -> Option<Paper> {
    let mut path = [0u16; 32768];
    if SystemParametersInfoW(
        SPI_GETDESKWALLPAPER,
        path.len() as _,
        path.as_mut_ptr().cast(),
        0,
    ) == 0
        || path[0] == 0
    {
        return None;
    }
    let mut token = 0;
    let input = GdiplusStartupInput {
        GdiplusVersion: 1,
        SuppressExternalCodecs: 1,
        ..std::mem::zeroed()
    };
    if GdiplusStartup(&mut token, &input, null_mut()) != 0 {
        return None;
    }
    let mut image = null_mut();
    let mut out = None;
    if GdipLoadImageFromFile(path.as_ptr(), &mut image) == 0 {
        let (mut w, mut h) = (0, 0);
        GdipGetImageWidth(image, &mut w);
        GdipGetImageHeight(image, &mut h);
        if w > 0 && h > 0 {
            let scale = 640. / w.max(h) as f32;
            let width = ((w as f32 * scale).round() as usize).max(1);
            let height = ((h as f32 * scale).round() as usize).max(1);
            let mut pixels = vec![[0u8; 4]; width * height];
            let mut bitmap = null_mut();
            if GdipCreateBitmapFromScan0(
                width as _,
                height as _,
                (width * 4) as _,
                0x26200a,
                pixels.as_mut_ptr().cast(),
                &mut bitmap,
            ) == 0
            {
                let mut g = null_mut();
                if GdipGetImageGraphicsContext(bitmap.cast(), &mut g) == 0 {
                    GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
                    let ok = GdipDrawImageRectI(g, image, 0, 0, width as _, height as _) == 0;
                    GdipDeleteGraphics(g);
                    if ok {
                        out = Some(Paper {
                            width,
                            height,
                            pixels,
                        })
                    }
                }
                GdipDisposeImage(bitmap.cast());
            }
        }
        GdipDisposeImage(image);
    }
    GdiplusShutdown(token);
    out
}
// Neutral tint only; the slider never affects alpha, blur, or shadow.
fn tint(mut px:Pixel,light:bool,shade:u8)->Pixel{
    let delta=(shade.min(100) as f32-50.)/50.;
    if delta==0.{return px;}
    let (to,amount)=if delta>0.{(0.,delta*if light{0.18}else{0.35})}else{(255.,-delta*if light{0.55}else{0.12})};
    let amount=if !light&&delta<0.{let lum=px[0]as f32*0.072+px[1]as f32*0.715+px[2]as f32*0.213;amount.min(((112.-lum)/(255.-lum).max(1.)).max(0.))}else{amount};
    for c in &mut px[..3]{*c=(*c as f32+(to-*c as f32)*amount).round()as u8;}
    px
}
impl Paper {
    fn soften(&mut self, radius: usize) {
        if radius == 0 {
            return;
        }
        let mut tmp = self.pixels.clone();
        // Sliding box filter, constant cost per pixel at any radius.
        let count = (2 * radius + 1) as u16;
        for (lines, len, stride, step) in [
            (self.height, self.width, self.width, 1),
            (self.width, self.height, 1, self.width),
        ]
        .repeat(2)
        {
            for line in 0..lines {
                let at = |x: usize| line * stride + x.min(len - 1) * step;
                let mut sum = [0u16; 3];
                for x in 0..=2 * radius {
                    let q = self.pixels[at(x.saturating_sub(radius))];
                    for k in 0..3 {
                        sum[k] += q[k] as u16
                    }
                }
                for x in 0..len {
                    let old = self.pixels[at(x.saturating_sub(radius))];
                    let new = self.pixels[at(x + radius + 1)];
                    let p = &mut tmp[at(x)];
                    for k in 0..3 {
                        p[k] = (sum[k] / count) as u8;
                        sum[k] = sum[k] - old[k] as u16 + new[k] as u16;
                    }
                }
            }
            std::mem::swap(&mut self.pixels, &mut tmp);
        }
    }
    fn sample(&self, x: f32, y: f32) -> [f32; 3] {
        let x = x.clamp(0., (self.width - 1) as f32);
        let y = y.clamp(0., (self.height - 1) as f32);
        let i = x as usize;
        let j = y as usize;
        let row = |r: usize, k: usize| {
            let p = &self.pixels[r * self.width..];
            p[i][k] as f32 * (1. - x.fract()) + p[(i + 1).min(self.width - 1)][k] as f32 * x.fract()
        };
        std::array::from_fn(|k| {
            row(j, k) * (1. - y.fract()) + row((j + 1).min(self.height - 1), k) * y.fract()
        })
    }
    fn render(
        &self,
        (left, top, w, h, mw, mh): (i32, i32, i32, i32, i32, i32),
        light: bool,
        shade: u8,
    ) -> Vec<Pixel> {
        let scale = (self.width as f32 / mw as f32).min(self.height as f32 / mh as f32);
        let circle = w == h;
        let unit = w as f32 / if circle { 176. } else { 340. };
        let radius=if circle {88.} else if w>3*h {h as f32*0.5/unit} else {24.};
        let mut frame = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let u = (x as f32 + 0.5 - w as f32 * 0.5) / unit;
                let v = (y as f32 + 0.5 - h as f32 * 0.5) / unit;
                // Signed distance to a rounded rectangle and outward surface normal.
                let a = if circle { u.abs() } else { u.abs() - (170.-radius) };
                let b = if circle {
                    v.abs()
                } else {
                    v.abs() - (h as f32 * 0.5 / unit - radius)
                };
                let length = (a.max(0.).powi(2) + b.max(0.).powi(2)).sqrt();
                let d = radius - length - a.max(b).min(0.);
                let (nx, ny) = if length > 0. {
                    (
                        u.signum() * a.max(0.) / length,
                        v.signum() * b.max(0.) / length,
                    )
                } else {
                    (0., 0.)
                };
                let bevel = (1. - d / 13.).clamp(0., 1.);
                let bend = bevel * bevel * 29.;
                let sx = (left + x - mw / 2) as f32 - nx * bend * unit;
                let sy = (top + y - mh / 2) as f32 - ny * bend * unit;
                let rgb = self.sample(
                    sx * scale + self.width as f32 * 0.5,
                    sy * scale + self.height as f32 * 0.5,
                );
                let lum = rgb[0] * 0.072 + rgb[1] * 0.715 + rgb[2] * 0.213;
                let dim = (0.92 - lum * 0.00195) * (1. - 0.09 * bevel);
                let mut p = [255; 4];
                for k in 0..3 {
                    let c = ((rgb[k] - lum) * 1.13 + lum) * dim + [12., 8., 6.][k];
                    p[k] = if light {
                        (rgb[k] * 0.32 + [173., 172., 170.][k] - bevel * 8.) as u8
                    } else {
                        c as u8
                    };
                }
                frame.push(tint(p,light,shade));
            }
        }
        frame
    }
}
pub unsafe fn with_frame<T>(
    h: HWND,
    i: usize,
    blur: u8,
    light: bool,
    shade: u8,
    f: impl FnOnce(&[Pixel]) -> T,
) -> T {
    let mut r = std::mem::zeroed();
    GetWindowRect(h, &mut r);
    let mut m = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as _,
        ..std::mem::zeroed()
    };
    GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m);
    let m = m.rcMonitor;
    let pad = surface::pad(h);
    r.left += pad;
    r.top += pad;
    r.right -= pad;
    r.bottom -= pad;
    let key = (
        r.left - m.left,
        r.top - m.top,
        r.right - r.left,
        r.bottom - r.top,
        m.right - m.left,
        m.bottom - m.top,
    );
    CACHE.with_borrow_mut(|c| {
        let paper = c.paper.get_or_insert_with(|| {
            let p = load().unwrap_or(Paper {
                width: 1,
                height: 1,
                pixels: vec![[74, 53, 32, 255]],
            });

            p
        });
        if c.light[i] != light
            || c.blur[i] != blur
            || c.shade[i] != shade
            || c.frames[i].as_ref().map(|v| v.0) != Some(key)
        {
            c.light[i] = light;
            c.blur[i] = blur;
            c.shade[i] = shade;
            let mut paper = paper.clone();
            paper.soften(blur as usize);
            c.frames[i] = Some((key, paper.render(key, light, shade)))
        }
        f(&c.frames[i].as_ref().unwrap().1)
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shade_is_independent(){for (light,p) in [(true,[200,200,200,255]),(false,[70,70,70,255])]{let pale=tint(p,light,0);let deep=tint(p,light,100);assert!(pale[0]>p[0]&&deep[0]<p[0]);assert_eq!(tint(p,light,50),p);assert_eq!(pale[3],p[3]);assert_eq!(deep[3],p[3]);}}
    #[test]
    fn glass() {
        let mut p = Paper {
            width: 640,
            height: 360,
            pixels: (0..640 * 360)
                .map(|i| {
                    if i % 640 < 320 {
                        [220, 20, 20, 255]
                    } else {
                        [20, 20, 220, 255]
                    }
                })
                .collect(),
        };
        p.soften(3);
        assert!(p.pixels[319][0] > 20 && p.pixels[319][0] < 220);
        let a = p.render((307, 0, 340, 176, 640, 360), false, 50);
        let b = p.render((0, 0, 340, 176, 640, 360), false, 50);
        assert_ne!(a[88 * 340 + 160], b[88 * 340 + 160]);
        for (w, h) in [(340, 176), (176, 176), (340, 64)] {
            let dark = p.render((0, 0, w, h, 640, 360), false, 50);
            let light = p.render((0, 0, w, h, 640, 360), true, 50);
            let center = ((h / 2) * w + w / 2) as usize;
            let brightness = |px: Pixel| px[..3].iter().map(|v| *v as u32).sum::<u32>();
            assert!(brightness(light[center]) > brightness(dark[center]));
        }
        let bent = a[88 * 340 + 3];
        assert!(bent[2] > bent[0]);
    }
}
