//! The only data passed to the sequencer is the time of an onset.
#[cfg(target_os = "macos")]
mod platform {
    // Query the hardware key-down COUNT. No event tap, keyboard layout, text
    // conversion, Accessibility permission or recording of individual keys.
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceCounterForEventType(state: i32, event: u32) -> u32;
    }
    fn count() -> u32 {
        // kCGEventSourceStateHIDSystemState, kCGEventKeyDown
        unsafe { CGEventSourceCounterForEventType(1, 10) }
    }
    pub struct Input(u32);
    impl Input {
        pub fn open() -> Self {
            Self(count())
        }
        pub fn poll(&mut self) -> bool {
            let new = count();
            let changed = self.0 != new;
            self.0 = new;
            changed
        }
        pub fn scope(&self) -> &'static str {
            "Type in any app to change the tempo"
        }
        pub fn local(&self) -> bool {
            false
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use evdev::{Device, EventType};
    use std::{env, io::ErrorKind, ptr};
    use x11_dl::xlib;

    pub struct XKeys {
        api: xlib::Xlib,
        display: *mut xlib::Display,
        previous: [i8; 32],
    }
    impl Drop for XKeys {
        fn drop(&mut self) {
            unsafe {
                (self.api.XCloseDisplay)(self.display);
            }
        }
    }
    impl XKeys {
        fn open() -> Option<Self> {
            let api = xlib::Xlib::open().ok()?;
            let display = unsafe { (api.XOpenDisplay)(ptr::null()) };
            if display.is_null() {
                return None;
            }
            let mut x = Self {
                api,
                display,
                previous: [0; 32],
            };
            x.tap();
            Some(x)
        }
        fn tap(&mut self) -> bool {
            let mut down = [0_i8; 32];
            unsafe {
                (self.api.XQueryKeymap)(self.display, down.as_mut_ptr().cast());
            }
            let fresh = down
                .iter()
                .zip(self.previous)
                .any(|(&now, then)| now & !then != 0);
            self.previous = down;
            fresh
        }
    }

    pub enum Input {
        X11(Box<XKeys>),
        Device(Box<Device>),
        Focused,
    }

    impl Input {
        pub fn open() -> Self {
            if let Some(path) = env::var_os("KEYSETTE_INPUT_DEVICE") {
                let opened = Device::open(path).and_then(|d| {
                    d.set_nonblocking(true)?;
                    Ok(d)
                });
                match opened {
                    Ok(d) => return Self::Device(Box::new(d)),
                    Err(e) => eprintln!("Keysette could not open the selected keyboard ({e})."),
                }
            }
            // Xwayland only sees part of a Wayland session. Don't misrepresent
            // it as system-wide, and never request elevated device access.
            if env::var_os("WAYLAND_DISPLAY").is_none()
                && env::var("XDG_SESSION_TYPE").as_deref() != Ok("wayland")
                && let Some(x) = XKeys::open()
            {
                return Self::X11(Box::new(x));
            }
            Self::Focused
        }
        pub fn scope(&self) -> &'static str {
            match self {
                Self::Focused => "Type here  ·  This window only",
                Self::X11(_) => "Type in any X11 app to change the tempo",
                Self::Device(_) => "Following the selected keyboard",
            }
        }
        pub fn local(&self) -> bool {
            matches!(self, Self::Focused)
        }
        pub fn poll(&mut self) -> bool {
            match self {
                Self::X11(x) => x.tap(),
                Self::Device(d) => {
                    let result = d.fetch_events().map(|events| {
                        // Drain the entire batch so a burst cannot trail into the next poll.
                        let mut tap = false;
                        for event in events {
                            tap |= event.event_type() == EventType::KEY && event.value() == 1;
                        }
                        tap
                    });
                    match result {
                        Ok(fresh) => fresh,
                        Err(ref e) if e.kind() == ErrorKind::WouldBlock => false,
                        Err(_) => {
                            *self = Self::Focused;
                            false
                        }
                    }
                }
                Self::Focused => false,
            }
        }
    }
}
pub use platform::Input;
