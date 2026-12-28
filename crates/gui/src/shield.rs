//! Windows' own UAC shield icon (DESIGN.md "vJoy control", 2: on "Let SideStick do it"), from the system's stock
//! icons, as an egui texture: loaded once, kept in egui's memory.

use eframe::egui;
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, ReleaseDC,
};
use windows_sys::Win32::UI::Shell::{
    SHGSI_ICON, SHGSI_LARGEICON, SHGetStockIconInfo, SHSTOCKICONINFO, SIID_SHIELD,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

/// The shield, or None when Windows won't give it (the button then goes without).
pub fn texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique("uac-shield");
    if let Some(cached) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return cached;
    }
    let loaded = pixels().map(|(size, rgba)| {
        let image = egui::ColorImage::from_rgba_unmultiplied(size, &rgba);
        ctx.load_texture("uac-shield", image, egui::TextureOptions::LINEAR)
    });
    ctx.data_mut(|d| d.insert_temp(id, loaded.clone()));
    loaded
}

/// The large shield's pixels (RGBA, top row first).
fn pixels() -> Option<([usize; 2], Vec<u8>)> {
    unsafe {
        let mut info: SHSTOCKICONINFO = std::mem::zeroed();
        info.cbSize = size_of::<SHSTOCKICONINFO>() as u32;
        if SHGetStockIconInfo(SIID_SHIELD, SHGSI_ICON | SHGSI_LARGEICON, &mut info) != 0
            || info.hIcon.is_null()
        {
            return None;
        }
        let mut icon: ICONINFO = std::mem::zeroed();
        let got = GetIconInfo(info.hIcon, &mut icon) != 0;
        DestroyIcon(info.hIcon);
        if !got {
            return None;
        }
        let out = read(icon.hbmColor);
        DeleteObject(icon.hbmColor);
        DeleteObject(icon.hbmMask);
        out
    }
}

/// A 32-bit color bitmap's pixels, BGRA turned RGBA.
unsafe fn read(
    bitmap: windows_sys::Win32::Graphics::Gdi::HBITMAP,
) -> Option<([usize; 2], Vec<u8>)> {
    if bitmap.is_null() {
        return None;
    }
    unsafe {
        let mut bm: BITMAP = std::mem::zeroed();
        if GetObjectW(bitmap, size_of::<BITMAP>() as i32, (&raw mut bm).cast()) == 0 {
            return None;
        }
        let (w, h) = (bm.bmWidth, bm.bmHeight);
        if w <= 0 || h <= 0 {
            return None;
        }
        let mut header: BITMAPINFO = std::mem::zeroed();
        header.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            // Negative: top row first.
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut px = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(std::ptr::null_mut());
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            h as u32,
            px.as_mut_ptr().cast(),
            &mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(std::ptr::null_mut(), dc);
        if lines == 0 {
            return None;
        }
        let no_alpha = px.chunks(4).all(|p| p[3] == 0);
        for p in px.chunks_mut(4) {
            p.swap(0, 2);
            if no_alpha {
                // An icon without alpha: black is its background.
                p[3] = if p[..3].iter().any(|&c| c > 0) {
                    255
                } else {
                    0
                };
            }
        }
        Some(([w as usize, h as usize], px))
    }
}
