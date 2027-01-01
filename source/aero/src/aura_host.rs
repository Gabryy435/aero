//! Aero's side of the Aura worker process.
//!
//! The ASUS SDK loads vendor drivers into its host and was observed ending that host
//! with a fail-fast (0xC0000409) while merely listing devices. It therefore runs in a
//! dedicated worker, started only by an explicit takeover: a crash there
//! cannot stop Aero, its mouse settings or a running macro. The known cause is handled in
//! aura.rs; should it end anyway before taking control, the request starts it once more.
//!
//! One JSON line per command goes to the worker's stdin. Closing stdin is the release
//! request, so control also returns to ASUS if Aero itself is terminated.

use crate::aura_protocol::{AuraDevice, Color, DISCOVER, MARK, Paint, RELEASED, Reply, WORKER_FLAG};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::{
    io::{AsRawHandle, RawHandle},
    process::CommandExt,
};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

/// The x64 SDK needs about 90 seconds on the reference PC, 84 of them in ASUS's
/// Kingston RAM module. That module also finishes the scan of a canceled worker, so an
/// immediate second takeover waits for two. keyboard.js waits slightly longer.
const APPLY_TIMEOUT: Duration = Duration::from_secs(280);
/// Once in control, a color change is immediate.
const UPDATE_TIMEOUT: Duration = Duration::from_secs(15);
/// One fresh process is allowed after a discovery crash. A switch is never retried.
const ATTEMPTS: usize = 2;
const POLL: Duration = Duration::from_millis(100);
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

struct Worker {
    process: Child,
    commands: ChildStdin,
    replies: Receiver<Reply>,
    controlling: bool,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn WaitForSingleObject(handle: RawHandle, timeout: u32) -> u32;
}

impl Worker {
    fn alive(&self) -> bool {
        const WAIT_TIMEOUT: u32 = 258;
        // A zero wait on the owned handle does not accidentally match a reused PID.
        unsafe { WaitForSingleObject(self.process.as_raw_handle(), 0) == WAIT_TIMEOUT }
    }

    fn exchange(
        &mut self,
        line: &str,
        deadline: Instant,
        wanted: &mut dyn FnMut() -> bool,
    ) -> Result<Reply, String> {
        if !wanted() {
            return Err("disconnected".into());
        }
        if Instant::now() >= deadline {
            return Err("auraTimeout".into());
        }
        writeln!(self.commands, "{line}").map_err(|_| "auraStopped")?;
        loop {
            match self.replies.recv_timeout(POLL) {
                Ok(Reply {
                    error: Some(code), ..
                }) => return Err(code),
                Ok(reply) => {
                    if !wanted() {
                        return Err("disconnected".into());
                    }
                    if Instant::now() >= deadline {
                        return Err("auraTimeout".into());
                    }
                    return Ok(reply);
                }
                Err(RecvTimeoutError::Disconnected) => return Err("auraStopped".into()),
                Err(RecvTimeoutError::Timeout) if !wanted() => return Err("disconnected".into()),
                Err(RecvTimeoutError::Timeout) if !self.alive() => return Err("auraStopped".into()),
                Err(RecvTimeoutError::Timeout) if Instant::now() >= deadline => {
                    return Err("auraTimeout".into());
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

pub struct AuraHost {
    // Present only while Aero holds, or is acquiring, control of Aura.
    worker: Option<Worker>,
    worker_command: fn(bool) -> std::io::Result<Command>,
    /// Look for every kind of device, not only keyboards. Decided before a takeover.
    all: bool,
    devices: Vec<AuraDevice>,
}

/// `all` picks the 64-bit SDK, the only one that lists memory, boards and the rest.
fn worker_for(app: &std::path::Path, all: bool) -> std::io::Result<Command> {
    let helper = app.with_file_name("AeroAura.exe");
    // The x86 SDK can list keyboards only and answers sooner than the x64 one.
    // Do not silently switch SDK after a grant.
    let mut command = if !all && crate::aura::AuraLighting::x86_registered() {
        if !helper.is_file() {
            return Err(std::io::ErrorKind::NotFound.into());
        }
        Command::new(helper)
    } else {
        Command::new(app)
    };
    command.arg(WORKER_FLAG);
    Ok(command)
}

impl Default for AuraHost {
    fn default() -> Self {
        Self {
            worker: None,
            worker_command: |all| worker_for(&std::env::current_exe()?, all),
            all: false,
            devices: Vec::new(),
        }
    }
}

impl AuraHost {
    pub fn has_control(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|w| w.controlling && w.alive())
    }

    /// Counts only for the next takeover: a running worker keeps the devices it has.
    pub fn reach(&mut self, all: bool) {
        self.all = all;
    }

    pub fn devices(&self) -> &[AuraDevice] {
        &self.devices
    }

    /// One frame of colors, a string per device. Any failure gives control back to ASUS.
    pub fn paint(&mut self, frame: Vec<String>) -> Result<(), String> {
        let line = serde_json::to_string(&Paint { paint: frame }).map_err(|_| "error")?;
        let result = match &mut self.worker {
            Some(w) if w.controlling => w.exchange(&line, Instant::now() + UPDATE_TIMEOUT, &mut || true).map(|_| ()),
            _ => return Err("notExposed".into()),
        };
        if result.is_err() {
            let _ = self.release(Duration::from_secs(5));
        }
        result
    }

    /// Blocks until the SDK accepts the color. wanted() is polled meanwhile; once it
    /// turns false the worker is told to stop and never goes on to take control.
    pub fn apply(
        &mut self,
        color: &str,
        brightness: u8,
        wanted: &mut dyn FnMut() -> bool,
    ) -> Result<usize, String> {
        let result = self.request(color, brightness, wanted);
        if result.is_err() {
            // Whatever failed, control goes back to ASUS and USB becomes usable again.
            let _ = self.release(Duration::from_secs(5));
        }
        result
    }

    fn request(
        &mut self,
        color: &str,
        brightness: u8,
        wanted: &mut dyn FnMut() -> bool,
    ) -> Result<usize, String> {
        let line = serde_json::to_string(&Color {
            color: color.into(),
            brightness,
        })
        .map_err(|_| "error")?;
        let taking_over = !self.worker.as_ref().is_some_and(|w| w.controlling);
        let patience = if taking_over {
            APPLY_TIMEOUT
        } else {
            UPDATE_TIMEOUT
        };
        let deadline = Instant::now() + patience;
        let mut attempt = 1;
        loop {
            let worker = match &mut self.worker {
                Some(active) => active,
                None => {
                    let command = (self.worker_command)(self.all).map_err(|_| "serviceUnavailable")?;
                    self.worker.insert(start(command)?)
                }
            };
            if taking_over {
                match worker.exchange(DISCOVER, deadline, wanted) {
                    Ok(reply) if reply.ready && reply.leds.is_none() => {}
                    Ok(_) => return Err("applyFailed".into()),
                    Err(code) if code == "auraStopped" && attempt < ATTEMPTS => {
                        self.release(Duration::from_secs(1))?;
                        if !wanted() {
                            return Err("disconnected".into());
                        }
                        attempt += 1;
                        continue;
                    }
                    Err(code) => return Err(code),
                }
            }
            // From here on even a lost reply could mean Aura has changed mode.
            // Request a confirmed release on failure, never resubmit a color.
            worker.controlling = true;
            let mut reply = worker.exchange(&line, deadline, wanted)?;
            if let Some(devices) = reply.devices.take() {
                self.devices = devices;
            }
            return reply
                .leds
                .filter(|n| !reply.ready && (1..=4096).contains(n))
                .ok_or_else(|| "applyFailed".to_string());
        }
    }

    /// Give control back and wait for the worker to confirm it by exiting cleanly.
    pub fn release(&mut self, patience: Duration) -> Result<(), String> {
        self.devices.clear();
        let Some(worker) = self.worker.take() else {
            return Ok(());
        };
        let Worker {
            mut process,
            commands,
            controlling,
            ..
        } = worker;
        drop(commands);
        let deadline = Instant::now() + patience;
        loop {
            match process.try_wait() {
                Ok(Some(status)) if status.code() == Some(RELEASED) => return Ok(()),
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
                // Still busy or gone without confirming. The worker keeps releasing on
                // its own and ends itself soon after; it is never killed halfway.
                _ if controlling => return Err("releaseFailed".into()),
                // Aero never had control, and the closed channel keeps it that way.
                _ => return Ok(()),
            }
        }
    }
}

fn start(mut command: Command) -> Result<Worker, String> {
    let mut process = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|_| "serviceUnavailable")?;
    let commands = process.stdin.take().ok_or("error")?;
    let output = process.stdout.take().ok_or("error")?;
    let (tx, replies) = mpsc::channel();
    // Keep draining even without a pending command: a full pipe would stall the SDK.
    thread::spawn(move || {
        for line in BufReader::new(output).split(b'\n').map_while(Result::ok) {
            if let Some(reply) = parse(&line)
                && tx.send(reply).is_err()
            {
                break;
            }
        }
    });
    Ok(Worker {
        process,
        commands,
        replies,
        controlling: false,
    })
}

fn parse(line: &[u8]) -> Option<Reply> {
    let text = String::from_utf8_lossy(line);
    serde_json::from_str(text.rsplit_once(MARK)?.1.trim()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    /// Opt in by supplying a release executable and confirming the global effect.
    /// No test color is invented. Only the current keyboard's saved USB choice
    /// may be used. The user's preferences and the mouse are never written.
    #[test]
    #[ignore = "takes system-wide Aura control and restores the saved USB frame"]
    fn live_aura_round_trip() {
        use crate::falchion;
        use serde_json::Value;
        assert_eq!(
            std::env::var("AERO_CONFIRM_GLOBAL_AURA").as_deref(),
            Ok("YES")
        );
        let exe = std::env::var("AERO_RELEASE_EXE").unwrap();
        assert!(std::path::Path::new(&exe).is_absolute());
        let path = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
            .join("AeroHub/falchion-lighting.json");
        let saved = std::fs::read(&path).unwrap();
        let pref: Value = serde_json::from_slice(&saved).unwrap();
        let id = pref["instance"].as_str().unwrap();
        let color = pref["frame"]["color"].as_str().unwrap();
        let brightness = u8::try_from(pref["frame"]["brightness"].as_u64().unwrap()).unwrap();
        assert!(
            brightness <= 100 && pref["provider"] == "hid" && pref["frame"]["effect"] == "static"
        );
        let mut present = || {
            falchion::connected_ids().is_ok_and(|ids| ids == [id])
                && std::fs::read(&path).is_ok_and(|v| v == saved)
        };
        assert!(present());
        assert_eq!(falchion::probe(id).unwrap(), Some("static"));
        let mut host = AuraHost {
            worker: None,
            all: false,
            devices: vec![],
            worker_command: |_| {
                worker_for(std::path::Path::new(
                    &std::env::var_os("AERO_RELEASE_EXE").unwrap(),
                ), false)
            },
        };
        let start = Instant::now();
        let result = host.apply(color, brightness, &mut present);
        println!("Aura SDK response {result:?} in {:?}", start.elapsed());
        let release = host.release(Duration::from_secs(8));
        println!("Release {release:?}");
        release.unwrap();
        assert!(
            present(),
            "device or preference changed, skipping USB restore"
        );
        let restored = falchion::apply(id, &crate::keyboard::Frame { color: color.into(), brightness, effect: "static".into(), color2: None, color3: None, more: vec![], random: false, speed: 2, pace: None, direction: "right".into(), width: None, pattern: None });
        println!("USB {color} at {brightness}%: {restored:?}");
        assert_eq!(restored.unwrap(), Some("static"));
        assert!(result.unwrap() > 0);
    }

    fn shell(script: &str) -> Command {
        let mut command = Command::new("cmd.exe");
        command.raw_arg(format!("/d /c {script}"));
        command
    }

    fn hosted(script: &str, controlling: bool) -> AuraHost {
        let worker = start(shell(script)).unwrap();
        AuraHost {
            worker: Some(Worker {
                controlling,
                ..worker
            }),
            all: false,
            devices: vec![],
            worker_command: |_| Err(std::io::ErrorKind::NotFound.into()),
        }
    }

    #[test]
    fn driver_noise_on_stdout_is_ignored() {
        assert!(parse(b"[info] [IPCClient] Connected to service successfully.\r").is_none());
        let noisy = format!("can't load MsIo.dll(SMB)! {MARK}{{\"leds\":87,\"error\":null}}\r");
        assert_eq!(parse(noisy.as_bytes()).unwrap().leds, Some(87));
        assert!(parse(format!("{MARK}not json").as_bytes()).is_none());
    }

    #[test]
    fn a_crashing_sdk_is_an_error_and_leaves_usb_available() {
        // Same exit code the ASUS SDK produced on the reference PC.
        let mut host = AuraHost {
            worker: None,
            all: false,
            devices: vec![],
            worker_command: |_| Ok(shell("exit 3221226505")),
        };
        let start = Instant::now();
        assert_eq!(
            host.apply("#A879FF", 60, &mut || true).unwrap_err(),
            "auraStopped"
        );
        assert!(!host.has_control());
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_crash_while_listing_is_retried_within_the_same_request() {
        static STARTS: AtomicUsize = AtomicUsize::new(0);
        let mut host = AuraHost {
            worker: None,
            all: false,
            devices: vec![],
            worker_command: |_| {
                Ok(match STARTS.fetch_add(1, SeqCst) {
                    0 => shell("exit 3221226505"),
                    _ => shell(&format!(
                        "echo {MARK}{{\"ready\":true}}& echo {MARK}{{\"leds\":69,\"error\":null}}& findstr /v aero >nul"
                    )),
                })
            },
        };
        assert_eq!(host.apply("#A879FF", 60, &mut || true), Ok(69));
        assert_eq!(STARTS.load(SeqCst), 2);
        assert!(host.has_control());
        let _ = host.release(Duration::from_secs(2));
    }

    #[test]
    fn crash_after_discovery_never_restarts_the_acquisition() {
        static STARTS: AtomicUsize = AtomicUsize::new(0);
        let mut host = AuraHost {
            worker: None,
            all: false,
            devices: vec![],
            worker_command: |_| {
                STARTS.fetch_add(1, SeqCst);
                Ok(shell(&format!("echo {MARK}{{\"ready\":true}}& exit 3")))
            },
        };
        assert!(host.apply("#A879FF", 60, &mut || true).is_err());
        assert_eq!(STARTS.load(SeqCst), 1);
        assert!(!host.has_control());
    }

    #[test]
    fn timeout_and_dead_worker_do_not_claim_control() {
        let mut host = hosted("findstr /v aero >nul & exit 0", false);
        let worker = host.worker.as_mut().unwrap();
        let result = worker.exchange(DISCOVER, Instant::now(), &mut || true);
        assert_eq!(result.err().as_deref(), Some("auraTimeout"));
        assert!(!host.has_control());
        host.release(Duration::from_secs(2)).unwrap();
        let mut gone = hosted("exit 3", true);
        gone.worker.as_mut().unwrap().process.wait().unwrap();
        assert!(!gone.has_control());
    }

    #[test]
    fn a_cancelled_request_stops_retrying() {
        let mut host = AuraHost {
            worker: None,
            all: false,
            devices: vec![],
            worker_command: |_| Ok(shell("exit 3221226505")),
        };
        let mut questions = 0;
        let mut wanted = || {
            questions += 1;
            questions < 3
        };
        assert!(host.apply("#A879FF", 60, &mut wanted).is_err());
        assert!(!host.has_control() && questions < 6, "{questions}");
    }

    #[test]
    fn a_crash_while_in_control_is_never_retried() {
        // Taking control again has to be the user's decision.
        let mut host = hosted("exit 3221226505", true);
        assert_eq!(
            host.apply("#A879FF", 60, &mut || true).unwrap_err(),
            "auraStopped"
        );
        assert!(!host.has_control());
    }

    #[test]
    fn frames_go_only_to_a_worker_in_control_and_a_dead_one_lets_go() {
        // Answers the takeover with its devices, then one frame.
        let mut host = AuraHost {
            worker: None,
            all: false,
            devices: vec![],
            worker_command: |_| Ok(shell(&format!(
                "echo {MARK}{{\"ready\":true}}& echo {MARK}{{\"leds\":2,\"devices\":[{{\"name\":\"M602\",\"kind\":524288,\"width\":2,\"height\":1,\"lights\":2}}]}}& echo {MARK}{{\"leds\":2}}& findstr /v aero >nul"
            ))),
        };
        assert_eq!(host.paint(vec![]).unwrap_err(), "notExposed");
        assert_eq!(host.apply("#A879FF", 60, &mut || true), Ok(2));
        assert_eq!(host.devices()[0].name, "M602");
        assert_eq!(host.paint(vec!["FF000000FF00".into()]), Ok(()));
        let _ = host.release(Duration::from_secs(2));
        assert!(host.devices().is_empty());
        let mut gone = hosted("exit 3", true);
        assert_eq!(gone.paint(vec![]).unwrap_err(), "auraStopped");
        assert!(!gone.has_control());
    }

    #[test]
    fn unplugging_or_sleep_stops_a_pending_takeover() {
        // Reads stdin until it closes, never answers: a listing that is still running.
        let mut host = hosted("findstr /v aero >nul & exit 0", false);
        let mut polls = 0;
        let result = host.apply("#A879FF", 60, &mut || {
            polls += 1;
            polls < 3
        });
        assert_eq!(result.unwrap_err(), "disconnected");
        assert!(!host.has_control());
    }

    #[test]
    fn closing_the_channel_is_the_release_request() {
        let mut host = hosted("findstr /v aero >nul & exit 0", true);
        assert_eq!(host.release(Duration::from_secs(10)), Ok(()));
        assert!(!host.has_control());
        let mut host = hosted("findstr /v aero >nul & exit 1", true);
        assert!(host.release(Duration::from_secs(10)).is_err());
        assert!(
            !host.has_control(),
            "a failed release must not lock out USB"
        );
    }
}
