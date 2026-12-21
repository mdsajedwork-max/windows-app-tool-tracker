//! App side of the elevated helper: launch with one UAC prompt, then one pipe connection per request.

use common::protocol::{read_msg, write_msg, Req, Resp};
use std::fs::OpenOptions;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

pub struct Helper {
    pipe: String,
}

/// Holds the running helper; starts it (one UAC prompt) the first time admin work is needed.
pub struct Elevation {
    helper: std::sync::Mutex<Option<std::sync::Arc<Helper>>>,
    pub profile: String,
    pub declined: std::sync::atomic::AtomicBool,
}

impl Elevation {
    pub fn new() -> Elevation {
        Elevation {
            helper: Default::default(),
            profile: std::env::var("USERPROFILE").unwrap_or_default(),
            declined: Default::default(),
        }
    }

    pub fn get(&self, engine: &crate::engine::Engine) -> Result<std::sync::Arc<Helper>, String> {
        use crate::engine::Ev;
        use std::sync::atomic::Ordering;
        let mut g = self.helper.lock().unwrap();
        if let Some(h) = g.as_ref() {
            if h.alive() {
                return Ok(h.clone());
            }
        }
        engine.send(Ev::Elevation {
            state: "prompting".into(),
        });
        match Helper::launch(&self.profile) {
            Ok(h) => {
                let h = std::sync::Arc::new(h);
                *g = Some(h.clone());
                self.declined.store(false, Ordering::Relaxed);
                engine.send(Ev::Elevation {
                    state: "granted".into(),
                });
                Ok(h)
            }
            Err(e) => {
                if e == "declined" {
                    self.declined.store(true, Ordering::Relaxed);
                }
                engine.send(Ev::Elevation {
                    state: if e == "declined" {
                        "declined".into()
                    } else {
                        format!("error: {e}")
                    },
                });
                Err(e)
            }
        }
    }
}

fn helper_exe() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    [
        "toolshed-helper.exe",
        "toolshed-helper-x86_64-pc-windows-msvc.exe",
    ]
    .iter()
    .map(|n| dir.join(n))
    .find(|p| p.exists())
}

impl Helper {
    /// Starts the helper elevated. Err("declined") when the user says no to UAC.
    pub fn launch(profile: &str) -> Result<Helper, String> {
        let exe = helper_exe().ok_or("helper not found next to the app")?;
        let sid = common::current_user_sid().ok_or("cannot read user SID")?;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
            ^ ((std::process::id() as u128) << 64);
        let pipe = format!("toolshed-{:x}", nonce);
        let params = HSTRING::from(format!("{pipe} {sid} {} \"{profile}\"", std::process::id()));
        let file = HSTRING::from(exe.as_os_str());
        let verb = HSTRING::from("runas");
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: PCWSTR(verb.as_ptr()),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(params.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        unsafe { ShellExecuteExW(&mut info) }.map_err(|_| "declined".to_string())?;
        let h = Helper { pipe };
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(15) {
            if h.alive() {
                return Ok(h);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err("helper did not start".into())
    }

    pub fn alive(&self) -> bool {
        matches!(self.request(&Req::Ping, |_| {}), Ok(Resp::Ok))
    }

    /// Sends one request; `on` gets progress messages; returns the final message.
    pub fn request(&self, req: &Req, mut on: impl FnMut(&Resp)) -> io::Result<Resp> {
        let mut f = OpenOptions::new()
            .read(true)
            .write(true)
            .open(format!(r"\\.\pipe\{}", self.pipe))?;
        write_msg(&mut f, req)?;
        loop {
            let r: Resp = read_msg(&mut f)?;
            if r.is_final() {
                return Ok(r);
            }
            on(&r);
        }
    }
}
