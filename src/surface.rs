use super::*;
use windows::core::{Error, Result};

pub const PAD: i32 = 16;
// Use one scale for window dimensions, shadow, drawing and hit testing.
pub fn compact_pixels(dip: i32,dpi: u32) -> i32 { (dip*dpi as i32*3+192)/384 }
pub unsafe fn pad(h: HWND) -> i32 {
    let mut r=std::mem::zeroed();GetClientRect(h,&mut r);
    compact_pixels(if r.right==r.bottom {11}else{PAD},GetDpiForWindow(h)).max(1)
}
#[test]
fn compact_dimensions() {
    assert_eq!((compact_pixels(340,96),compact_pixels(176,96),compact_pixels(PAD,96)),(255,132,12));
    assert_eq!(compact_pixels(340,144),383);
    assert_eq!(compact_pixels(118,96),89);
    assert_eq!(compact_pixels(64,96),48);
    assert!(distance(12.5,36.,279,72,12)<0.);
    assert!(distance(12.5,12.5,279,72,12)>0.);
}

// Signed distance in physical pixels. Negative inside the glass.
pub fn distance(x: f32, y: f32, width: i32, height: i32, p: i32) -> f32 {
    let (w, h) = (width as f32 * 0.5, height as f32 * 0.5);
    if width == height {
        return ((x - w).powi(2) + (y - h).powi(2)).sqrt() - w + p as f32;
    }
    let r = if width > 3*height { h-p as f32 } else { (width - 2 * p) as f32 * 24. / 340. };
    let a = (x - w).abs() - w + p as f32 + r;
    let b = (y - h).abs() - h + p as f32 + r;
    (a.max(0.).powi(2) + b.max(0.).powi(2)).sqrt() + a.max(b).min(0.) - r
}
fn composite(pixels: &mut [[u8; 4]], w: i32, h: i32, p: i32, strength: u8) {
    let scale = p as f32 / PAD as f32;
    for y in 0..h {
        for x in 0..w {
            if w != h && w <= 3*h && x > 3 * p && x < w - 3 * p && y > p && y < h - p - 1 {
                continue;
            }
            let d = distance(x as f32 + 0.5, y as f32 + 0.5, w, h, p);
            if d <= -0.75 {
                continue;
            }
            let coverage = (0.5 - d / 1.5).clamp(0., 1.);
            let a = coverage * coverage * (3. - 2. * coverage);
            let z = d.max(0.) / scale;
            // A tight contact shadow plus diffuse ambient shadow, both neutral black.
            let shadow = 0.19 * (-z / 2.0).exp() + 0.20 * (-0.5 * (z / 5.0).powi(2)).exp();
            let px = &mut pixels[(y * w + x) as usize];
            for c in &mut px[..3] {
                *c = (*c as f32 * a).round() as u8
            }
            px[3] = (255. * (a + (1. - a) * shadow * strength as f32 / 50.)).round() as u8;
        }
    }
}
pub struct Surface {
    pub dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut [u8; 4],
    w: i32,
    h: i32,
    p: i32,
}
impl Surface {
    pub unsafe fn new(w: i32, h: i32, p: i32) -> Result<Self> {
        let mut info: BITMAPINFO = std::mem::zeroed();
        let b = &mut info.bmiHeader;
        b.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as _;
        b.biWidth = w;
        b.biHeight = -h;
        b.biPlanes = 1;
        b.biBitCount = 32;
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return Err(Error::from_win32());
        }
        let mut ptr = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
        if bitmap.is_null() {
            DeleteDC(dc);
            return Err(Error::from_win32());
        }
        let previous = SelectObject(dc, bitmap);
        Ok(Self {
            dc,
            bitmap,
            previous,
            bits: ptr.cast(),
            w,
            h,
            p,
        })
    }
    pub unsafe fn present(&mut self, hwnd: HWND, style: appearance::Style) -> Result<()> {
        GdiFlush();
        composite(
            std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize),
            self.w,
            self.h,
            self.p,
            style[2],
        );
        self.submit(hwnd, style[0])
    }
    pub unsafe fn picture(&mut self, data: &[u8], w: usize, h: usize, dy: i32) {
        self.picture_scaled(data, w, h, dy, 100)
    }
    pub unsafe fn picture_scaled(&mut self, data: &[u8], w: usize, h: usize, dy: i32, percent: usize) {
        let pixels = std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize);
        pixels.fill([0; 4]);
        let size = ((self.w - 2 * self.p).min(self.h - 2 * self.p) as usize * percent / 100).max(1);
        let width = size * w / w.max(h);
        let height = size * h / w.max(h);
        if percent == 100 && w == size && h == size && dy == 0 {
            for y in 0..h {
                let k = (y + self.p as usize) * self.w as usize + self.p as usize;
                std::ptr::copy_nonoverlapping(
                    data.as_ptr().add(y * w * 4),
                    pixels[k..k + w].as_mut_ptr().cast::<u8>(),
                    w * 4,
                );
            }
            return;
        }
        for y in 0..height {
            for x in 0..width {
                let j = 4 * ((y * h / height) * w + x * w / width);
                let k = (y + (self.h as usize - height) / 2).saturating_add_signed(dy as isize)
                    * self.w as usize
                    + x
                    + (self.w as usize - width) / 2;
                if let Some(px) = pixels.get_mut(k) {
                    px.copy_from_slice(&data[j..j + 4]);
                }
            }
        }
    }
    pub unsafe fn avatar(&mut self, hwnd: HWND, index: usize, style: appearance::Style, light: bool) -> Result<()> {
        let pixels = std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize);
        let size = (self.w - 2 * self.p) as usize;
        glass::with_frame(hwnd, index, style[1], light, style[3], |back| {
            for (row, bg) in pixels
                .chunks_exact_mut(self.w as usize)
                .skip(self.p as usize)
                .zip(back.chunks_exact(size))
            {
                for (px, base) in row[self.p as usize..].iter_mut().zip(bg) {
                    let inv = 255 - px[3] as u16;
                    for k in 0..3 {
                        px[k] = px[k].saturating_add(((base[k] as u16 * inv + 127) / 255) as u8);
                    }
                    px[3] = 255;
                }
            }
        });
        self.present(hwnd, style)
    }
    pub unsafe fn submit(&mut self, hwnd: HWND, transparency: u8) -> Result<()> {
        let blend = BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: ((100 - transparency) as u16 * 255 / 100) as u8,
            AlphaFormat: 1,
        };
        let size = SIZE {
            cx: self.w,
            cy: self.h,
        };
        if UpdateLayeredWindow(
            hwnd,
            null_mut(),
            null(),
            &size,
            self.dc,
            &POINT { x: 0, y: 0 },
            0,
            &blend,
            ULW_ALPHA,
        ) == 0
        {
            return Err(Error::from_win32());
        }
        Ok(())
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn smooth_corners_and_shadow() {
        for p in [16, 20, 24, 32] {
            let (w, h) = (340 * p / 16 + 2 * p, 176 * p / 16 + 2 * p);
            let mut pixels = vec![[255; 4]; (w * h) as usize];
            composite(&mut pixels, w, h, p, 50);
            let at = |x, y| pixels[(y * w + x) as usize];
            assert_eq!(at(0, 0), [0; 4]);
            assert_eq!(at(w / 2, h / 2), [255; 4]);
            assert!(at(p - 1, h / 2)[3] > at(p / 2, h / 2)[3]);
            assert_eq!(at(p - 2, h / 2)[0], 0);
            assert!((p..3 * p).any(|x| {
                let v = at(x, x)[0];
                v > 0 && v < 255
            }));
            assert!(pixels.iter().all(|v| v[0] <= v[3]));
        }
    }
}
