//! The text recognition that every Windows 10 and 11 has. Nothing leaves the computer.
//!
//! It is a part of WinRT. A library for all of that would be much larger than what is needed here, so its functions are
//! called by their number in the table of each object, as `windows.media.ocr.h` and the other headers of Windows tell them.

use journal::experience::Words;
use std::ffi::c_void;
use std::mem::transmute_copy;
use std::ptr::null_mut;
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows_sys::core::{GUID, HRESULT, HSTRING};

const OCR_ENGINE: GUID = GUID::from_u128(0x5bffa85a_3384_3540_9940_699120d428a8);
const LANGUAGE: GUID = GUID::from_u128(0x9b0252ac_0c27_44f8_b792_9793fb66c63e);
const BITMAP: GUID = GUID::from_u128(0xdf0385db_672f_4a9d_806e_c2442f343e86);
const BUFFER: GUID = GUID::from_u128(0x320b7e22_3cb0_4cdf_8663_1d28910065eb);
const ASYNC_INFO: GUID = GUID::from_u128(0x00000036_0000_0000_c000_000000000046);

const MULTITHREADED: i32 = 1;
/// `BitmapPixelFormat_Gray8`
const GRAY: usize = 62;

#[link(name = "combase", kind = "raw-dylib")]
unsafe extern "system" {
    fn RoInitialize(kind: i32) -> HRESULT;
    fn RoUninitialize();
    fn RoGetActivationFactory(class: HSTRING, id: *const GUID, factory: *mut *mut c_void) -> HRESULT;
    fn WindowsCreateString(text: *const u16, length: u32, string: *mut HSTRING) -> HRESULT;
    fn WindowsDeleteString(string: HSTRING) -> HRESULT;
    fn WindowsGetStringRawBuffer(string: HSTRING, length: *mut u32) -> *const u16;
}

/// A picture in shades of grey, row by row.
pub(super) struct Gray {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

/// All the text in a picture, or `None` when it cannot be read until then. It takes a few hundredths of a second, and the first
/// time everything has to be loaded, so it needs a thread of its own.
pub(super) fn recognize(picture: &Gray, until: Instant) -> Option<Vec<Words>> {
    if picture.pixels.is_empty() || picture.pixels.len() != picture.width * picture.height {
        return None;
    }
    let _started = Started::new()?;
    unsafe { read(picture, until) }
}

/// WinRT is there for this thread until the end.
struct Started;

impl Started {
    fn new() -> Option<Self> {
        (unsafe { RoInitialize(MULTITHREADED) } >= 0).then_some(Self)
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

struct Text(HSTRING);

impl Text {
    fn new(text: &str) -> Option<Self> {
        let letters: Vec<u16> = text.encode_utf16().collect();
        let mut string = null_mut();
        let result = unsafe { WindowsCreateString(letters.as_ptr(), letters.len() as u32, &mut string) };
        (result >= 0).then_some(Self(string))
    }

    fn read(&self) -> String {
        let mut length = 0;
        let letters = unsafe { WindowsGetStringRawBuffer(self.0, &mut length) };
        if letters.is_null() {
            return String::new();
        }
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(letters, length as usize) })
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        unsafe { WindowsDeleteString(self.0) };
    }
}

/// An object of WinRT. The first thing in it is the table of its functions.
struct Object(*mut c_void);

impl Object {
    /// The factory of a class.
    fn factory(class: &str, id: &GUID) -> Option<Self> {
        let class = Text::new(class)?;
        let mut factory = null_mut();
        let result = unsafe { RoGetActivationFactory(class.0, id, &mut factory) };
        Self::of(result, factory)
    }

    fn of(result: HRESULT, object: *mut c_void) -> Option<Self> {
        (result >= 0 && !object.is_null()).then_some(Self(object))
    }

    /// The function with this number.
    ///
    /// # Safety
    /// `F` must be the type of exactly that function.
    unsafe fn function<F: Copy>(&self, number: usize) -> F {
        let table = *(self.0 as *const *const *const c_void);
        transmute_copy(&*table.add(number))
    }

    /// Calls a function that takes nothing and gives one value.
    unsafe fn get<T>(&self, number: usize, mut value: T) -> Option<T> {
        let function: unsafe extern "system" fn(*mut c_void, *mut T) -> HRESULT = self.function(number);
        (function(self.0, &mut value) >= 0).then_some(value)
    }

    unsafe fn object(&self, number: usize) -> Option<Self> {
        Self::of(0, self.get(number, null_mut())?)
    }

    /// The same for a function that takes one value: a number, or a pointer.
    unsafe fn object_for(&self, number: usize, value: usize) -> Option<Self> {
        let function: unsafe extern "system" fn(*mut c_void, usize, *mut *mut c_void) -> HRESULT = self.function(number);
        let mut object = null_mut();
        let result = function(self.0, value, &mut object);
        Self::of(result, object)
    }

    unsafe fn text(&self, number: usize) -> Option<String> {
        Some(Text(self.get(number, null_mut())?).read())
    }

    /// Everything in a list.
    unsafe fn items(&self) -> Vec<Self> {
        let count = self.get(7, 0u32).unwrap_or_default();
        (0..count as usize).filter_map(|at| self.object_for(6, at)).collect()
    }
}

impl Drop for Object {
    fn drop(&mut self) {
        unsafe {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 = self.function(2);
            release(self.0);
        }
    }
}

/// Reads English best, because digits are the same everywhere, or else what the player reads.
unsafe fn engine() -> Option<Object> {
    let engines = Object::factory("Windows.Media.Ocr.OcrEngine", &OCR_ENGINE)?;
    let english = || {
        let tag = Text::new("en-US")?;
        let language = Object::factory("Windows.Globalization.Language", &LANGUAGE)?.object_for(6, tag.0 as usize)?;
        engines.object_for(9, language.0 as usize)
    };
    english().or_else(|| engines.object(10))
}

unsafe fn bitmap(picture: &Gray) -> Option<Object> {
    let buffers = Object::factory("Windows.Security.Cryptography.CryptographicBuffer", &BUFFER)?;
    let copy: unsafe extern "system" fn(*mut c_void, u32, *const u8, *mut *mut c_void) -> HRESULT = buffers.function(9);
    let mut buffer = null_mut();
    let result = copy(buffers.0, picture.pixels.len() as u32, picture.pixels.as_ptr(), &mut buffer);
    let buffer = Object::of(result, buffer)?;

    let bitmaps = Object::factory("Windows.Graphics.Imaging.SoftwareBitmap", &BITMAP)?;
    type Create = unsafe extern "system" fn(*mut c_void, *mut c_void, usize, i32, i32, *mut *mut c_void) -> HRESULT;
    let create: Create = bitmaps.function(9);
    let mut bitmap = null_mut();
    let result = create(bitmaps.0, buffer.0, GRAY, picture.width as i32, picture.height as i32, &mut bitmap);
    Object::of(result, bitmap)
}

unsafe fn read(picture: &Gray, until: Instant) -> Option<Vec<Words>> {
    let bitmap = bitmap(picture)?;
    let working = engine()?.object_for(6, bitmap.0 as usize)?;
    wait(&working, until)?;
    let lines = working.object(8)?.object(6)?;
    Some(lines.items().iter().filter_map(|line| words(line)).collect())
}

/// Returns when the work is done, and `None` when it has failed.
unsafe fn wait(working: &Object, until: Instant) -> Option<()> {
    let query: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT = working.function(0);
    let mut info = null_mut();
    let result = query(working.0, &ASYNC_INFO, &mut info);
    let info = Object::of(result, info)?;
    loop {
        match info.get(7, 0i32)? {
            1 => return Some(()),
            0 if Instant::now() < until => sleep(Duration::from_millis(2)),
            _ => return None,
        }
    }
}

/// A line with the place of all its words together.
unsafe fn words(line: &Object) -> Option<Words> {
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Place {
        left: f32,
        top: f32,
        width: f32,
        height: f32,
    }
    let places: Vec<Place> = line.object(6)?.items().iter().filter_map(|word| word.get(6, Place::default())).collect();
    let first = places.first()?;
    let top = places.iter().map(|place| place.top).fold(first.top, f32::min);
    let bottom = places.iter().map(|place| place.top + place.height).fold(first.top, f32::max);
    Some(Words { text: line.text(7)?, left: first.left, top, height: bottom - top })
}

/// The widest and the highest picture that can be read, or `None` when this Windows cannot read at all.
pub(super) fn largest_side() -> Option<usize> {
    let _started = Started::new()?;
    unsafe {
        engine()?;
        let side = Object::factory("Windows.Media.Ocr.OcrEngine", &OCR_ENGINE)?.get(6, 0u32)?;
        Some(side as usize)
    }
}
