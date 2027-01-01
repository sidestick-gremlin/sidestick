use super::*;

const LIGHT: Color = Color::rgb(0, 0, 170);

fn png(image: RgbaImage) -> Vec<u8> {
    let mut out = Vec::new();
    let to = &mut Cursor::new(&mut out);
    DynamicImage::from(image)
        .write_to(to, ImageFormat::Png)
        .unwrap();
    out
}

fn jpg(image: &RgbaImage) -> Vec<u8> {
    let mut out = Vec::new();
    let rgb = DynamicImage::from(image.clone()).into_rgb8();
    let to = &mut Cursor::new(&mut out);
    DynamicImage::from(rgb)
        .write_to(to, ImageFormat::Jpeg)
        .unwrap();
    out
}

fn plain(width: u32, height: u32, p: [u8; 4]) -> RgbaImage {
    RgbaImage::from_pixel(width, height, Rgba(p))
}

/// Drawn `side` big on its light.
fn drawn(r: &Ready, side: u32, light: Color) -> Vec<Color> {
    let mut all = [light.r, light.g, light.b, 255].repeat((side * side) as usize);
    r.draw(&mut all, side, (0, 0), side, light, |c| c);
    let (pixels, _) = all.as_chunks();
    (pixels.iter())
        .map(|&[r, g, b, _]| Color::rgb(r, g, b))
        .collect()
}

#[test]
fn a_file_is_taken_as_a_small_copy() {
    let image = plain(1000, 500, [200, 40, 0, 255]);
    for (file, bytes) in [("a.png", png(image.clone())), ("a.jpg", jpg(&image))] {
        let (picture, copy) = take(file, &bytes).unwrap();
        assert_eq!(picture, OwnPicture::of(file, &bytes));
        assert!(sidestick_core::screen::picture::is_png(&copy));
        let copy = image::load_from_memory(&copy).unwrap().into_rgba8();
        assert_eq!(copy.dimensions(), (256, 128), "{file}: its shape kept");
        let p = copy.get_pixel(128, 64);
        assert!(p[0].abs_diff(200) < 5 && p[1].abs_diff(40) < 5, "{p:?}");
    }
    // A small one as it is; a very long one still has a pixel across.
    let size = |w, h| {
        let (_, copy) = take("a.png", &png(plain(w, h, [9; 4]))).unwrap();
        image::load_from_memory(&copy)
            .unwrap()
            .into_rgba8()
            .dimensions()
    };
    assert_eq!(size(40, 30), (40, 30));
    assert_eq!(size(4000, 1), (256, 1));
}

/// A photo's turn is in what it says besides: applied, then gone with the rest.
#[test]
fn a_photo_is_upright_and_says_nothing_else() {
    let mut photo = jpg(&plain(300, 100, [200, 200, 200, 255]));
    // An Exif block with "turn me right" alone, after the file's first two bytes.
    let tiff = b"Exif\0\0MM\0\x2A\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
    let mut exif = vec![0xFF, 0xE1, 0, tiff.len() as u8 + 2];
    exif.extend(tiff);
    photo.splice(2..2, exif);
    let (_, copy) = take("photo.jpg", &photo).unwrap();
    let has = |what: &[u8]| copy.windows(what.len()).any(|w| w == what);
    assert!(!has(b"Exif") && !has(b"eXIf"));
    let copy = image::load_from_memory(&copy).unwrap();
    assert!(copy.height() > copy.width());
}

#[test]
fn what_isnt_taken() {
    let good = png(plain(50, 50, [9, 9, 9, 255]));
    assert!(take("a.txt", &good).is_ok(), "by what's in it");
    for wrong in [
        &b""[..],
        b"GIF89a\x01\0\x01\0\0\0\0",
        b"<svg/>",
        &good[..60],
    ] {
        assert_eq!(take("a.png", wrong), Err(Refused::NotAPicture));
    }
    let heavy = vec![0; FILE_MOST as usize + 1];
    assert_eq!(take("a.png", &heavy), Err(Refused::TooBig));
    // A few bytes that say how many pixels: looked at before any is made.
    let says = |width: u32, height: u32| {
        let mut huge = good.clone();
        huge[16..20].copy_from_slice(&width.to_be_bytes());
        huge[20..24].copy_from_slice(&height.to_be_bytes());
        let mut crc = flate2::Crc::new();
        crc.update(&huge[12..29]);
        huge[29..33].copy_from_slice(&crc.sum().to_be_bytes());
        take("a.png", &huge)
    };
    assert_eq!(says(60_000, 60_000), Err(Refused::TooBig));
    assert_eq!(says(4000, 4001), Err(Refused::TooBig));
    assert_eq!(
        says(4000, 4000),
        Err(Refused::NotAPicture),
        "16 million: read"
    );
}

/// The light takes the place of its black, JPG's too; with no light it's as it was made.
#[test]
fn the_light_takes_the_place_of_the_black() {
    let mut image = plain(64, 64, [4, 4, 4, 255]);
    for x in 32..64 {
        for y in 0..64 {
            image.put_pixel(x, y, Rgba([240, 180, 0, 255]));
        }
    }
    let r = Ready::of(image);
    let p = drawn(&r, 64, LIGHT);
    assert!(p[64 * 32 + 8].b.abs_diff(170) < 6, "{}", p[64 * 32 + 8]);
    assert_eq!(p[64 * 32 + 50], Color::rgb(240, 180, 0));
    let dark = drawn(&r, 64, Color::OFF);
    assert_eq!(dark[64 * 32 + 8], Color::rgb(4, 4, 4));
    assert_eq!(dark[64 * 32 + 50], Color::rgb(240, 180, 0));
    // A darker shade lets some of the light through, never a hole beside it.
    let shade = |n: u8| drawn(&Ready::of(plain(8, 8, [n, n, n, 255])), 8, LIGHT)[0].b;
    assert!(
        shade(30) > 120 && shade(90) < 100,
        "{} {}",
        shade(30),
        shade(90)
    );
}

/// One with a shape of its own keeps its black, the light around it. One with round corners alone is a finished one.
#[test]
fn a_see_through_picture_keeps_its_black() {
    let holed = |hole: u32| {
        let mut image = plain(100, 100, [0, 0, 0, 255]);
        for x in 0..hole {
            for y in 0..100 {
                image.put_pixel(x, y, Rgba([255, 255, 255, 0]));
            }
        }
        drawn(&Ready::of(image), 100, LIGHT)
    };
    let shaped = holed(40);
    assert_eq!((shaped[10], shaped[90]), (LIGHT, Color::OFF));
    let finished = holed(10);
    assert_eq!((finished[2], finished[90]), (LIGHT, LIGHT));
}

/// Whole, its light on its sides.
#[test]
fn a_long_one_is_whole() {
    let r = Ready::of(plain(100, 50, [255, 0, 0, 255]));
    let p = drawn(&r, 40, LIGHT);
    let at = |x: usize, y: usize| p[y * 40 + x];
    assert_eq!([at(20, 2), at(20, 37)], [LIGHT; 2]);
    assert_eq!(
        [at(0, 20), at(39, 20), at(20, 12)],
        [Color::rgb(255, 0, 0); 3]
    );
}

/// Every color corrected, what's outside cut.
#[test]
fn it_is_drawn_as_the_device_shows_colors() {
    let r = Ready::of(plain(10, 10, [255, 0, 0, 255]));
    let mut all = [1, 2, 3, 255].repeat(20 * 20);
    r.draw(&mut all, 20, (-5, 15), 10, LIGHT, |c| {
        Color::rgb(c.r / 2, 9, 9)
    });
    let (pixels, _) = all.as_chunks::<4>();
    assert_eq!(pixels[15 * 20], [127, 9, 9, 255]);
    let drawn = pixels.iter().filter(|p| **p != [1, 2, 3, 255]).count();
    assert_eq!(drawn, 25);
}

/// What the folder holds is what there is: added, taken off the list, deleted by hand, put back under another name.
#[test]
fn the_folder_says_what_there_is() {
    let dir = std::env::temp_dir().join(format!("sidestick-pictures-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(DELETED)).unwrap();
    let bytes = png(plain(20, 20, [255, 0, 0, 255]));
    let (gear, copy) = take("Gear.png", &bytes).unwrap();
    let (arm, _) = take("arm.png", b"")
        .map_or_else(|_| (OwnPicture::of("arm.png", b""), ()), |_| unreachable!());
    let file = |p: &OwnPicture| dir.join(format!("{p}.png"));
    std::fs::write(dir.join("notes.txt"), "mine").unwrap();
    std::fs::write(dir.join("gear.png"), &copy).unwrap();
    let mut s = Store {
        folder: dir.clone(),
        ..Store::default()
    };
    s.look(true);
    let now = Instant::now();
    assert!(s.copies.is_empty() && s.get(&gear, now).is_none());
    std::fs::write(file(&gear), &copy).unwrap();
    std::fs::write(file(&arm), "broken").unwrap();
    s.look(true);
    assert_eq!((s.copies.len(), s.changes), (2, 1));
    let first = s.get(&gear, now).unwrap();
    assert_eq!(s.get(&gear, now), Some(first.clone()), "read once");
    assert_eq!(s.get(&arm, now), None, "never a panic");
    assert!(s.have(&gear, now) && !s.have(&arm, now), "damaged");
    assert!(is_good(&file(&gear)) && !is_good(&file(&arm)));
    // The same file under another name is the same picture.
    assert_eq!(
        s.get(&OwnPicture::of("Other.png", &bytes), now),
        Some(first.clone())
    );
    // Another one added: this one isn't read again.
    s.look(true);
    assert_eq!(s.get(&gear, now), Some(first));
    assert_eq!(s.changes, 1, "nothing new");
    // Off the list: still drawn.
    std::fs::rename(file(&gear), dir.join(DELETED).join(format!("{gear}.png"))).unwrap();
    s.look(true);
    assert!(!s.copies[gear.mark()].listed && s.get(&gear, now).is_some());
    std::fs::remove_dir_all(&dir).unwrap();
    s.look(false);
    assert!(
        s.copies.is_empty() && s.get(&gear, now).is_none(),
        "gone by hand"
    );
    assert_eq!(s.changes, 3);
}

/// A file Windows refuses for a moment (an antivirus on one just written) is read again later, never taken for a damaged one.
#[cfg(windows)]
#[test]
fn a_copy_refused_once_comes_back() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = std::env::temp_dir().join(format!("sidestick-refused-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (gear, copy) = take("Gear.png", &png(plain(20, 20, [255, 0, 0, 255]))).unwrap();
    let file = dir.join(format!("{gear}.png"));
    std::fs::write(&file, &copy).unwrap();
    let mut s = Store {
        folder: dir.clone(),
        ..Store::default()
    };
    s.look(true);
    let held = (std::fs::OpenOptions::new().read(true).share_mode(0))
        .open(&file)
        .unwrap();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    assert!(s.get(&gear, at(0)).is_none());
    assert!(s.have(&gear, at(0)), "no warning for a moment's refusal");
    for t in (1000..=5000).step_by(1000) {
        assert!(s.get(&gear, at(t)).is_none());
    }
    assert!(!s.have(&gear, at(5000)), "said once it lasts");
    drop(held);
    assert!(s.get(&gear, at(5500)).is_none(), "not asked every time");
    let changes = s.changes;
    assert!(s.get(&gear, at(6000)).is_some(), "readable again");
    assert!(s.have(&gear, at(6000)));
    assert_eq!(s.changes, changes + 1, "its keys look again");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Looked at before any key draws it: a damaged copy is said at once, a good one is ready. The one test on the app's own folder.
#[test]
fn a_damaged_copy_is_known_before_its_key_shows_it() {
    let dir = std::env::temp_dir().join(format!("sidestick-checked-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let pictures = [1, 2].map(|n| {
        let (picture, copy) = take("a.png", &png(plain(20, 20, [255, n, 0, 255]))).unwrap();
        let copy = if n == 1 { copy } else { vec![0; copy.len()] };
        std::fs::write(dir.join(format!("{picture}.png")), copy).unwrap();
        picture
    });
    open(dir.clone());
    assert!(pictures.iter().all(have), "on the disk, not read yet");
    assert_eq!(pictures.each_ref().map(check), [true, false]);
    assert_eq!(pictures.each_ref().map(have), [true, false]);
    let s = store();
    let ready = (s.read.values()).filter(|r| matches!(r, Read::Good(_)));
    assert_eq!(ready.count(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}
