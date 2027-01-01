//! The live move preview: eidos runs the game's own battle without a window
//! (`--preview-serve`, eidos docs/preview-serve.md) and kenon shows its
//! pictures. One process for as long as the page is open: commands go in as
//! JSON lines, answers and events come back as the `live` event, and each
//! picture is read from memory both share.

use std::io::{BufRead, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::{Arc, Mutex};

use kenon_core::preview::FIRST_LIVE as FIRST;
use serde::Serialize;
use tauri::{Emitter, Manager, State};

use crate::AppState;

const MAGIC: u32 = 0x5044_4945;
const HEADER: usize = 64;
/// Where the header says which frame of the animation the picture shows.
const FRAME: usize = 52;
/// Three buffers of the largest picture.
const LARGEST: usize = 1920 * 1080 * 4;
const SIZE: usize = HEADER + 3 * LARGEST;

#[derive(Default)]
pub struct Live(Mutex<Option<Running>>);

struct Running {
    child: Child,
    stdin: ChildStdin,
    pictures: Option<Arc<Shared>>,
    name: String,
}

impl Drop for Running {
    fn drop(&mut self) {
        // Its stdin closes with this; it ends by itself. One that does not
        // is stopped.
        let _ = writeln!(self.stdin, "{{\"do\":\"quit\"}}");
        for _ in 0..20 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A view of the pictures' memory.
struct Shared {
    at: *const u8,
    #[cfg(windows)]
    handle: windows_sys::Win32::Foundation::HANDLE,
}
// Only read, and every read is checked by the buffer's counter.
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

impl Shared {
    #[cfg(windows)]
    fn open(name: &str) -> Option<Self> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Memory::{MapViewOfFile, OpenFileMappingW, FILE_MAP_READ};
        let wide: Vec<u16> = format!("Local\\eidos-{name}")
            .encode_utf16()
            .chain([0])
            .collect();
        // SAFETY: a name ending in 0, and a view of the size eidos makes;
        // mapping more than there is fails.
        unsafe {
            let handle = OpenFileMappingW(FILE_MAP_READ, 0, wide.as_ptr());
            if handle.is_null() {
                return None;
            }
            let at = MapViewOfFile(handle, FILE_MAP_READ, 0, 0, SIZE).Value;
            if at.is_null() {
                CloseHandle(handle);
                return None;
            }
            Some(Shared {
                at: at.cast(),
                handle,
            })
        }
    }

    #[cfg(unix)]
    fn open(name: &str) -> Option<Self> {
        let name = std::ffi::CString::new(format!("/eidos-{name}")).ok()?;
        // SAFETY: the file is checked to be as large as the view.
        unsafe {
            let fd = libc::shm_open(name.as_ptr(), libc::O_RDONLY, 0);
            if fd < 0 {
                return None;
            }
            let mut stat: libc::stat = std::mem::zeroed();
            let fits = libc::fstat(fd, &mut stat) == 0 && stat.st_size as usize >= SIZE;
            let at = if fits {
                libc::mmap(
                    std::ptr::null_mut(),
                    SIZE,
                    libc::PROT_READ,
                    libc::MAP_SHARED,
                    fd,
                    0,
                )
            } else {
                libc::MAP_FAILED
            };
            libc::close(fd);
            (at != libc::MAP_FAILED).then_some(Shared { at: at.cast() })
        }
    }

    fn u32(&self, at: usize) -> u32 {
        // SAFETY: header words, 4-aligned, inside the view.
        u32::from_le(unsafe { self.at.add(at).cast::<u32>().read_volatile() })
    }

    /// The newest picture, unless it is the one numbered `seen`: a header
    /// (number as u32, width, height, the animation's frame) and its pixels.
    fn newest(&self, seen: u32) -> Option<Vec<u8>> {
        if self.u32(0) != MAGIC {
            return None;
        }
        for _ in 0..4 {
            let number = self.u32(24);
            if number == 0 || number == seen {
                return None;
            }
            let (w, h) = (self.u32(8) as usize, self.u32(12) as usize);
            let (row, buffer) = (self.u32(16) as usize, self.u32(20) as usize);
            let frame = self.u32(FRAME);
            if self.u32(24) != number {
                continue;
            }
            let size = row * h;
            let at = self.u32(32) as usize + buffer * self.u32(36) as usize;
            if buffer > 2 || row != w * 4 || size == 0 || size > LARGEST || at + size > SIZE {
                return None;
            }
            let counter = self.u32(40 + 4 * buffer);
            if counter % 2 == 1 {
                continue;
            }
            let mut out = Vec::with_capacity(16 + size);
            for v in [number, w as u32, h as u32, frame] {
                out.extend_from_slice(&v.to_le_bytes());
            }
            // SAFETY: inside the view, as checked; a picture written at the
            // same time is thrown away by the counter.
            unsafe {
                std::ptr::copy_nonoverlapping(self.at.add(at), out.as_mut_ptr().add(16), size);
                out.set_len(16 + size);
            }
            std::sync::atomic::fence(std::sync::atomic::Ordering::Acquire);
            if self.u32(40 + 4 * buffer) == counter {
                return Some(out);
            }
        }
        None
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        #[cfg(windows)]
        // SAFETY: both are this view's own.
        unsafe {
            use windows_sys::Win32::Foundation::CloseHandle;
            use windows_sys::Win32::System::Memory::{UnmapViewOfFile, MEMORY_MAPPED_VIEW_ADDRESS};
            UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                Value: self.at as *mut _,
            });
            CloseHandle(self.handle);
        }
        #[cfg(unix)]
        // SAFETY: mapped with this size in `open`.
        unsafe {
            libc::munmap(self.at as *mut _, SIZE);
        }
    }
}

#[derive(Clone, Serialize)]
struct Said {
    /// The start it belongs to, so a page does not hear an older one.
    run: String,
    /// A line eidos wrote, as it is; none: it ended.
    line: Option<String>,
    /// Why it ended, when it refused.
    why: Option<String>,
}

/// Starts the preview for the open mod; a running one ends. Returns the
/// start's name, which its events carry.
#[tauri::command]
pub async fn live_start(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    live: State<'_, Live>,
    width: u32,
    height: u32,
    one_screen: bool,
    sound: bool,
) -> Result<String, String> {
    let bridge = state.need_bridge()?;
    let project = bridge.project().ok_or("no project is open")?;
    let code = bridge
        .code()
        .map(|c| c.game_code().to_string())
        .unwrap_or_default();
    let located = state.settings.lock().unwrap().eidos_path.clone();
    let exe = crate::eidos_program(located.as_deref(), FIRST)?;
    let profile = kenon_core::preview::profile_dir(&code).ok_or("no eidos user folder")?;
    let name = format!(
        "{}-{:x}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_micros() & 0xFFFF_FFFF_FFFF)
    );
    let args = kenon_core::preview::serve_args(
        &profile,
        &project.root,
        &name,
        &code,
        (width.clamp(64, 1920), height.clamp(36, 1080)),
        one_screen,
        sound,
    );
    // The old one first: two would share the mod's files and the sound.
    drop(live.0.lock().unwrap().take());
    let mut cmd = std::process::Command::new(&exe);
    cmd.args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("eidos did not start: {e}"))?;
    let (stdin, stdout, stderr) = (
        child.stdin.take().ok_or("eidos takes no commands")?,
        child.stdout.take(),
        child.stderr.take(),
    );
    *live.0.lock().unwrap() = Some(Running {
        child,
        stdin,
        pictures: None,
        name: name.clone(),
    });
    let say = move |app: &tauri::AppHandle, said: Said| {
        let _ = app.emit("live", said);
    };
    let (run, app2) = (name.clone(), app.clone());
    std::thread::spawn(move || {
        // Its last words on stderr say why it refused.
        let errors = std::thread::spawn(move || {
            let (mut own, mut last) = (None, None);
            for l in stderr
                .into_iter()
                .flat_map(|e| std::io::BufReader::new(e).lines().map_while(Result::ok))
            {
                if l.starts_with("usage: ") {
                    own = Some(format!("This needs eidos {FIRST} or later."));
                } else if l.starts_with("eidos: --preview") {
                    own = Some(l);
                } else if !l.trim().is_empty() {
                    last = Some(l);
                }
            }
            own.or(last)
        });
        if let Some(out) = stdout {
            for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                say(
                    &app2,
                    Said {
                        run: run.clone(),
                        line: Some(line),
                        why: None,
                    },
                );
            }
        }
        let why = errors.join().ok().flatten();
        let failed = {
            let live = app2.state::<Live>();
            let mut slot = live.0.lock().unwrap();
            match slot.as_mut().filter(|r| r.name == run) {
                Some(r) => {
                    let bad = r.child.wait().is_ok_and(|s| !s.success());
                    *slot = None;
                    bad
                }
                None => false,
            }
        };
        say(
            &app2,
            Said {
                run,
                line: None,
                why: why.filter(|_| failed),
            },
        );
    });
    Ok(name)
}

/// Sends one command, a JSON object.
#[tauri::command]
pub fn live_send(live: State<Live>, command: serde_json::Value) -> Result<(), String> {
    let mut slot = live.0.lock().unwrap();
    let run = slot.as_mut().ok_or("the preview is not running")?;
    writeln!(run.stdin, "{command}")
        .and_then(|()| run.stdin.flush())
        .map_err(|e| e.to_string())
}

/// Compiles a script's text and plays it: `command` is the play command
/// without its script. Returns each command's offset in the binary and its
/// line, which eidos's events are read with; nothing is sent when the text
/// does not compile.
#[tauri::command]
pub fn live_play(
    live: State<Live>,
    text: String,
    mut command: serde_json::Value,
) -> Result<Vec<(usize, usize)>, String> {
    use base64::Engine;
    let (bytes, lines) = kenon_core::effscript::assemble_lines(&text)?;
    command["script"] = base64::engine::general_purpose::STANDARD
        .encode(bytes)
        .into();
    live_send(live, command)?;
    Ok(lines)
}

/// The newest picture after `seen`, as [`Shared::newest`] gives it; empty
/// when there is none.
#[tauri::command]
pub async fn live_picture(
    live: State<'_, Live>,
    seen: u32,
) -> Result<tauri::ipc::Response, String> {
    let pictures = {
        let mut slot = live.0.lock().unwrap();
        slot.as_mut().and_then(|r| {
            if r.pictures.is_none() {
                r.pictures = Shared::open(&r.name).map(Arc::new);
            }
            r.pictures.clone()
        })
    };
    Ok(tauri::ipc::Response::new(
        pictures.and_then(|p| p.newest(seen)).unwrap_or_default(),
    ))
}

#[tauri::command]
pub fn live_stop(live: State<Live>) {
    drop(live.0.lock().unwrap().take());
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Memory::{
        CreateFileMappingW, MapViewOfFile, FILE_MAP_WRITE, PAGE_READWRITE,
    };

    /// The pictures' memory as eidos makes it, read back.
    #[test]
    fn pictures_come_through_shared_memory() {
        let name = format!("test-{}", std::process::id());
        let wide: Vec<u16> = format!("Local\\eidos-{name}")
            .encode_utf16()
            .chain([0])
            .collect();
        assert!(Shared::open(&name).is_none());
        unsafe {
            let handle = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                SIZE as u32,
                wide.as_ptr(),
            );
            let at = MapViewOfFile(handle, FILE_MAP_WRITE, 0, 0, SIZE)
                .Value
                .cast::<u8>();
            assert!(!at.is_null());
            let put = |o: usize, v: u32| at.add(o).cast::<u32>().write_volatile(v);
            let seen = Shared::open(&name).unwrap();
            assert!(seen.newest(0).is_none(), "no header yet");
            put(0, MAGIC);
            put(8, 4);
            put(12, 2);
            put(16, 16);
            put(20, 1);
            put(32, HEADER as u32);
            put(36, LARGEST as u32);
            put(FRAME, 12);
            assert!(seen.newest(0).is_none(), "no picture yet");
            put(24, 7);
            put(44, 2);
            for i in 0..32 {
                at.add(HEADER + LARGEST + i).write(i as u8);
            }
            let got = seen.newest(0).unwrap();
            assert_eq!(got.len(), 16 + 32);
            assert_eq!(got[..16], [7, 0, 0, 0, 4, 0, 0, 0, 2, 0, 0, 0, 12, 0, 0, 0]);
            assert_eq!(got[16..], (0..32).collect::<Vec<u8>>()[..]);
            assert!(seen.newest(7).is_none(), "already seen");
            put(44, 3);
            assert!(seen.newest(0).is_none(), "being written");
            put(44, 4);
            put(16, 20);
            assert!(seen.newest(0).is_none(), "another row size");
            CloseHandle(handle);
        }
    }
}
