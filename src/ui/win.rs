use super::*;
use crate::audio;
pub fn message(text: &str) {
    let wide: Vec<_> = text.encode_utf16().chain([0]).collect();
    unsafe {
        MessageBoxW(null_mut(), wide.as_ptr(), w!("Keysette"), MB_OK);
    }
}

#[derive(Default)]
pub(super) struct Keys(Cell<[u64; 4]>);
impl Keys {
    // A pressed-key bitmap is needed only to reject OS auto-repeat. No text
    // conversion, event list or per-key timing. Ignore standalone modifiers.
    fn press(&self, key: u16, up: bool) -> bool {
        if !matches!(key,8|9|13|32|46|48..=57|65..=90|96..=111|186..=192|219..=223|226) {
            return false;
        }
        let mut down = self.0.get();
        let word = &mut down[key as usize / 64];
        let mask = 1u64 << (key % 64);
        let fresh = *word & mask == 0;
        if up {
            *word &= !mask;
        } else {
            *word |= mask;
        }
        self.0.set(down);
        fresh && !up
    }
}

impl App {
    fn update_registration(&self, window: HWND) {
        let enabled = self.follow.get() && !self.c.pause.load(Relaxed);
        if self.registered.get() == enabled {
            return;
        }
        let device = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 6,
            dwFlags: if enabled {
                RIDEV_INPUTSINK | RIDEV_DEVNOTIFY
            } else {
                RIDEV_REMOVE
            },
            hwndTarget: if enabled { window } else { null_mut() },
        };
        let ok = unsafe { RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) };
        self.registered.set(enabled && ok != 0);
        self.keys.0.set([0; 4]);
        self.c.tap.store(0, Relaxed);
    }
    fn raw(&self, param: LPARAM) {
        if !self.registered.get() {
            return;
        }
        let mut raw = RAWINPUT::default();
        let mut size = size_of::<RAWINPUT>() as u32;
        let n = unsafe {
            GetRawInputData(
                param as HRAWINPUT,
                RID_INPUT,
                (&mut raw as *mut RAWINPUT).cast(),
                &mut size,
                size_of::<RAWINPUTHEADER>() as u32,
            )
        };
        if n == u32::MAX || raw.header.dwType != RIM_TYPEKEYBOARD {
            return;
        }
        // Type checked above. Only inspect the keyboard arm of the union.
        let k = unsafe { raw.data.keyboard };
        if k.MakeCode != 0xff && self.keys.press(k.VKey, k.Flags as u32 & RI_KEY_BREAK != 0) {
            self.c
                .tap
                .store(1 + self.start.elapsed().as_micros() as u64, Relaxed);
        }
    }
    fn action(&self, window: HWND, b: Button, x: i32) {
        match b {
            Button::Next => self.c.next.store(true, Relaxed),
            Button::Pause => {
                self.c.pause.fetch_xor(true, Relaxed);
                self.update_registration(window);
            }
            Button::Follow => {
                self.follow.set(!self.follow.get());
                self.update_registration(window);
            }
            Button::Volume => self
                .c
                .volume
                .store(((x - 292) * 100 / 158).clamp(0, 100) as u32, Relaxed),
            Button::Copy => {
                if clipboard(window, self.display_seed()) {
                    self.copied.set(Some(Instant::now()));
                }
            }
            Button::None => {}
        }
    }
}
fn clipboard(hwnd: HWND, seed: Seed) -> bool {
    let wide: Vec<_> = format!("{:032x}", seed.0)
        .encode_utf16()
        .chain([0])
        .collect();
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
        if mem.is_null() {
            return false;
        }
        let data = GlobalLock(mem);
        if data.is_null() {
            GlobalFree(mem);
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), data.cast::<u16>(), wide.len());
        GlobalUnlock(mem);
        let mut done = false;
        if OpenClipboard(hwnd) != 0 {
            done = EmptyClipboard() != 0 && !SetClipboardData(13, mem).is_null();
            CloseClipboard();
        }
        // Windows owns the block after a successful CF_UNICODETEXT transfer.
        if !done {
            GlobalFree(mem);
        }
        done
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // The application lives on the message-loop stack. No callback retains
    // its pointer beyond WM_NCDESTROY. Cell allows reentrant window messages.
    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const App;
        if let Some(app) = ptr.as_ref() {
            match msg {
                WM_INPUT => app.raw(l), // DefWindowProc handles foreground cleanup.
                WM_INPUT_DEVICE_CHANGE => app.keys.0.set([0; 4]),
                WM_TIMER => {
                    if IsIconic(hwnd) == 0 {
                        InvalidateRect(hwnd, null(), 0);
                    }
                    return 0;
                }
                WM_PAINT => {
                    let mut paint = PAINTSTRUCT::default();
                    let dc = BeginPaint(hwnd, &mut paint);
                    face::paint(dc, app);
                    EndPaint(hwnd, &paint);
                    return 0;
                }
                WM_ERASEBKGND => return 1,
                WM_MOUSEMOVE | WM_LBUTTONDOWN => {
                    let x = ((l as i16) as f32 / app.scale) as i32;
                    let y = (((l >> 16) as i16) as f32 / app.scale) as i32;
                    let b = hit(x, y);
                    app.hover.set(b);
                    if msg == WM_LBUTTONDOWN {
                        if b == Button::Volume {
                            app.dragging.set(true);
                            SetCapture(hwnd);
                        }
                        app.action(hwnd, b, x);
                    } else if app.dragging.get() {
                        app.action(hwnd, Button::Volume, x);
                    }
                    SetCursor(LoadCursorW(
                        null_mut(),
                        if b == Button::None {
                            IDC_ARROW
                        } else {
                            IDC_HAND
                        },
                    ));
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                WM_LBUTTONUP => {
                    if app.dragging.replace(false) {
                        ReleaseCapture();
                    }
                }
                WM_CAPTURECHANGED => app.dragging.set(false),
                WM_KEYDOWN if l & (1 << 30) == 0 => {
                    let key = match w as u16 {
                        VK_F8 => Button::Pause,
                        VK_F9 => Button::Next,
                        VK_F10 => Button::Follow,
                        _ => Button::None,
                    };
                    app.action(hwnd, key, 0);
                    return 0;
                }
                WM_DESTROY => {
                    app.follow.set(false);
                    app.update_registration(hwnd);
                    app.c.stop.store(true, Relaxed);
                    KillTimer(hwnd, 1);
                    PostQuitMessage(0);
                    return 0;
                }
                WM_NCDESTROY => {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                }
                _ => {}
            }
        }
        DefWindowProcW(hwnd, msg, w, l)
    }
}

pub fn run(conf: Config) -> Result<(), String> {
    unsafe {
        SetProcessDPIAware();
        let scale = GetDpiForSystem() as f32 / 96.;
        let state = App::new(conf, scale);
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: GetModuleHandleW(null()),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: w!("KeysettePlayer"),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: (W as f32 * scale).round() as i32,
            bottom: (H as f32 * scale).round() as i32,
        };
        AdjustWindowRect(&mut rect, style, 0);
        let window = CreateWindowExW(
            0,
            class.lpszClassName,
            w!("Keysette"),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            rect.right - rect.left,
            rect.bottom - rect.top,
            null_mut(),
            null_mut(),
            class.hInstance,
            null(),
        );
        if window.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        SetWindowLongPtrW(window, GWLP_USERDATA, (&state as *const App) as isize);
        state.update_registration(window);
        let audio = audio::launch(state.c.clone(), conf);
        SetTimer(window, 1, 40, None);
        ShowWindow(window, SW_SHOW);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
        state.c.stop.store(true, Relaxed);
        let _ = audio.join();
        Ok(())
    }
}

#[test]
fn ignores_repeat_and_modifiers() {
    let keys = Keys::default();
    assert!(!keys.press(16, false));
    assert!(keys.press(65, false));
    assert!(!keys.press(65, false));
    assert!(keys.press(66, false));
    assert!(!keys.press(65, true));
    assert!(keys.press(65, false));
}
