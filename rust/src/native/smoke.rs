//! Opt-in Win32 integration check. No screen capture or clipboard mutation.
use super::*;
use std::time::{Duration, Instant};

fn wait_for(mut condition: impl FnMut() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "Timed out waiting for Win32"
        );
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
#[ignore = "requires an interactive desktop and a free F19"]
fn interactive_wheel() {
    let (tx, rx) = mpsc::channel();
    let mut s = Settings {
        chord: "F19".into(),
        motion: true,
        ..Settings::default()
    };
    let ctx = egui::Context::default();
    wheel::warm();
    let native = Native::start(tx, ctx, s.clone());
    let hwnd = native.hwnd as HWND;
    assert!(!hwnd.is_null());
    let binding = || loop {
        match rx.recv_timeout(Duration::from_secs(3)).unwrap() {
            Event::Bound(chord) => break chord,
            Event::Toast(msg) => println!("{msg}"),
            _ => {}
        }
    };
    assert_eq!(binding().as_deref(), Some("F19"));
    let visible = || unsafe { IsWindowVisible(hwnd) != 0 };
    let original = unsafe { GetForegroundWindow() };
    assert!(!visible());
    // Send only the uncommon key we successfully reserved. Release even on panic.
    struct Held;
    impl Drop for Held {
        fn drop(&mut self) {
            unsafe { keybd_event(VK_F19 as u8, 0, KEYEVENTF_KEYUP, 0) }
        }
    }
    let mut latency = Vec::new();
    for _ in 0..3 {
        assert!(unsafe { GetAsyncKeyState(VK_F19 as i32) } >= 0);
        let now = Instant::now();
        let key = Held;
        unsafe { keybd_event(VK_F19 as u8, 0, 0, 0) }
        wait_for(visible);
        latency.push(now.elapsed());
        assert_eq!(original, unsafe { GetForegroundWindow() });
        drop(key);
        wait_for(|| !visible());
    }
    println!("F19 to WS_VISIBLE {latency:?}");
    assert!(!rx.try_iter().any(|e| matches!(e, Event::Run(..))));
    native.preview(true);
    wait_for(visible);
    assert_eq!(original, unsafe { GetForegroundWindow() });
    s.paused = true;
    native.sync(s.clone());
    assert!(binding().is_none());
    assert!(!visible());
    s.paused = false;
    native.sync(s);
    assert_eq!(binding().as_deref(), Some("F19"));
    drop(native);
    assert_eq!(unsafe { IsWindow(hwnd) }, 0);
}
