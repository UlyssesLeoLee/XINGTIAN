//! Owned Chromium child lifecycle management (pure std + minimal kernel32 Job Object FFI).
//! Never touches any process other than `self.child` and processes assigned to our own Job Object.

use crate::cdp::CdpClient;
use crate::json::{parse_json, JsonValue};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug)]
pub struct LaunchFailure {
    pub code: String,
    pub message: String,
    pub fallback_to_pure_std_attempted: bool,
}

impl std::fmt::Display for LaunchFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

#[cfg(windows)]
mod winjob {
    use std::ffi::c_void;

    #[repr(C)]
    pub struct JobObjectBasicLimitInformation {
        pub per_process_user_time_limit: i64,
        pub per_job_user_time_limit: i64,
        pub limit_flags: u32,
        pub minimum_working_set_size: usize,
        pub maximum_working_set_size: usize,
        pub active_process_limit: u32,
        pub affinity: usize,
        pub priority_class: u32,
        pub scheduling_class: u32,
    }

    #[repr(C)]
    pub struct IoCounters {
        pub read_operation_count: u64,
        pub write_operation_count: u64,
        pub other_operation_count: u64,
        pub read_transfer_count: u64,
        pub write_transfer_count: u64,
        pub other_transfer_count: u64,
    }

    #[repr(C)]
    pub struct JobObjectExtendedLimitInformation {
        pub basic_limit_information: JobObjectBasicLimitInformation,
        pub io_info: IoCounters,
        pub process_memory_limit: usize,
        pub job_memory_limit: usize,
        pub peak_process_memory_used: usize,
        pub peak_job_memory_used: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn CreateJobObjectW(attrs: *mut c_void, name: *const u16) -> *mut c_void;
        pub fn SetInformationJobObject(
            job: *mut c_void,
            info_class: i32,
            info: *const c_void,
            len: u32,
        ) -> i32;
        pub fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
        pub fn CloseHandle(handle: *mut c_void) -> i32;
        pub fn GetLastError() -> u32;
    }

    pub const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;
    pub const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: i32 = 9;
}

pub struct JobHandle {
    #[cfg(windows)]
    raw: *mut std::ffi::c_void,
}

impl JobHandle {
    pub fn new_for_child(child: &Child) -> (Self, bool, Option<String>) {
        #[cfg(windows)]
        unsafe {
            use std::os::windows::io::AsRawHandle;
            use winjob::*;
            let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
            if job.is_null() {
                return (
                    Self { raw: std::ptr::null_mut() },
                    false,
                    Some(format!("CreateJobObjectW failed err={}", GetLastError())),
                );
            }
            let mut info = std::mem::zeroed::<JobObjectExtendedLimitInformation>();
            info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                job,
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                &info as *const _ as *const _,
                std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
            );
            if ok == 0 {
                let err = GetLastError();
                CloseHandle(job);
                return (
                    Self { raw: std::ptr::null_mut() },
                    false,
                    Some(format!("SetInformationJobObject failed err={err}")),
                );
            }
            let proc_handle = child.as_raw_handle() as *mut std::ffi::c_void;
            let assigned = AssignProcessToJobObject(job, proc_handle);
            if assigned == 0 {
                let err = GetLastError();
                return (
                    Self { raw: job },
                    false,
                    Some(format!("AssignProcessToJobObject failed err={err}")),
                );
            }
            (Self { raw: job }, true, None)
        }
        #[cfg(not(windows))]
        {
            let _ = child;
            (Self {}, false, Some("non-Windows platform".to_string()))
        }
    }

    /// Closing the last handle to a KILL_ON_JOB_CLOSE job terminates ONLY processes
    /// inside our own job (this Chromium instance's process tree).
    pub fn close_now(&mut self) {
        #[cfg(windows)]
        unsafe {
            if !self.raw.is_null() {
                winjob::CloseHandle(self.raw);
                self.raw = std::ptr::null_mut();
            }
        }
    }
}

impl Drop for JobHandle {
    fn drop(&mut self) {
        self.close_now();
    }
}

pub struct ChromeInstance {
    pub child: Child,
    pub job: JobHandle,
    pub user_data_dir: PathBuf,
    pub user_data_dir_fwd: String,
    pub port: u16,
    pub browser_ws_url: String,
    pub page_ws_url: String,
    pub headless_mode: String,
    pub job_object_assigned: bool,
    pub job_object_note: Option<String>,
    pub closed: bool,
}

pub fn http_get_loopback(port: u16, path: &str, timeout_ms: u64) -> Result<String, String> {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let addr = ("127.0.0.1", port)
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .next()
        .ok_or("no loopback addr")?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(timeout_ms))
        .map_err(|e| format!("connect 127.0.0.1:{port} failed: {e}"))?;
    s.set_nodelay(true).ok();
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nAccept: application/json\r\n\r\n"
    );
    s.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    let mut tmp = [0u8; 8192];
    loop {
        // Early-return as soon as full Content-Length body has arrived (do NOT require TCP EOF).
        if let Some(hpos) = find_subslice(&buf, b"\r\n\r\n") {
            let hdr_str = String::from_utf8_lossy(&buf[..hpos]).to_ascii_lowercase();
            let body_start = hpos + 4;
            if let Some(cl_line) = hdr_str.lines().find(|l| l.starts_with("content-length:")) {
                if let Ok(n) = cl_line["content-length:".len()..].trim().parse::<usize>() {
                    if buf.len() >= body_start + n {
                        let body = String::from_utf8(buf[body_start..body_start + n].to_vec())
                            .map_err(|e| format!("body utf8: {e}"))?;
                        return Ok(body);
                    }
                }
            }
        }
        let now = Instant::now();
        if now >= deadline {
            // If headers + partial body already present, return error; otherwise timeout.
            return Err(format!("http get deadline exceeded ({} bytes buffered)", buf.len()));
        }
        s.set_read_timeout(Some(
            (deadline - now).min(Duration::from_millis(200)),
        ))
        .ok();
        match s.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
            Err(ref e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(e) => return Err(format!("http read error: {e}")),
        }
    }
    let text = String::from_utf8(buf).map_err(|e| format!("non-utf8 http response: {e}"))?;
    let (hdr, body) = text
        .split_once("\r\n\r\n")
        .ok_or("malformed HTTP response (no header terminator)")?;
    if !hdr.starts_with("HTTP/1.1 200") && !hdr.starts_with("HTTP/1.0 200") {
        return Err(format!("non-200 HTTP status: {}", hdr.lines().next().unwrap_or("")));
    }
    Ok(body.to_string())
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut std::ffi::c_void;
    fn GetExitCodeProcess(h: *mut std::ffi::c_void, code: *mut u32) -> i32;
}

#[cfg(windows)]
fn pid_is_running(pid: u32) -> bool {
    const STILL_ACTIVE: u32 = 259;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code);
        winjob::CloseHandle(h);
        ok != 0 && code == STILL_ACTIVE
    }
}

/// Returns (live_running_count, raw_cim_row_count). Raw Win32_Process rows can briefly
/// include ALREADY EXITED processes whose EPROCESS object is held open by external AV handles.
pub fn count_chrome_for_profile(user_data_dir_fwd: &str) -> Result<(u32, u32), String> {
    let safe = user_data_dir_fwd.replace('\'', "''");
    let script = format!(
        "$p = '{safe}'; $c = @(Get-CimInstance Win32_Process -Filter \"Name='chrome.exe'\" | Where-Object {{ $_.CommandLine -and (($_.CommandLine -replace '\\\\','/').Contains($p)) }}); $c | ForEach-Object {{ $_.ProcessId }}"
    );
    use std::io::Read as _;
    let mut child = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("failed to spawn powershell: {e}"))?;
    let ps_deadline = Instant::now() + Duration::from_secs(15);
    let mut exited = false;
    while Instant::now() < ps_deadline {
        match child.try_wait() {
            Ok(Some(_)) => { exited = true; break; }
            Ok(None) => std::thread::sleep(Duration::from_millis(30)),
            Err(_) => break,
        }
    }
    if !exited {
        let _ = child.kill();
        let _ = child.wait();
        return Err("powershell Win32_Process query exceeded 15s deadline".to_string());
    }
    let mut out_buf = Vec::new();
    if let Some(mut so) = child.stdout.take() {
        let _ = so.read_to_end(&mut out_buf);
    }
    let s = String::from_utf8_lossy(&out_buf).trim().to_string();
    let mut cim_rows = 0u32;
    let mut live = 0u32;
    for line in s.lines() {
        let t = line.trim();
        if t.is_empty() { continue; }
        let pid: u32 = t.parse().map_err(|e| format!("bad pid '{t}' in PS output '{s}': {e}"))?;
        cim_rows += 1;
        #[cfg(windows)]
        if pid_is_running(pid) { live += 1; }
        #[cfg(not(windows))]
        { live += 1; }
    }
    Ok((live, cim_rows))
}

fn fresh_profile_dir(tmp_root: &Path, label: &str) -> Result<PathBuf, LaunchFailure> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = tmp_root.join(format!(
        "route_c_poc_profile_{}_{}_{}",
        label,
        std::process::id(),
        nanos
    ));
    std::fs::create_dir_all(&dir).map_err(|e| LaunchFailure {
        code: "profile_dir_error".to_string(),
        message: format!("cannot create {}: {e}", dir.display()),
        fallback_to_pure_std_attempted: false,
    })?;
    Ok(dir)
}

impl ChromeInstance {
    pub fn launch(
        exe_path: &str,
        tmp_root: &Path,
        label: &str,
        extra_args: &[&str],
    ) -> Result<Self, LaunchFailure> {
        // Pre-spawn validation: structured engine_unavailable, never fallback.
        let exe = Path::new(exe_path);
        if !exe.is_file() {
            return Err(LaunchFailure {
                code: "engine_unavailable".to_string(),
                message: format!("Chromium executable not found at configured path: {exe_path}"),
                fallback_to_pure_std_attempted: false,
            });
        }
        let user_data_dir = fresh_profile_dir(tmp_root, label)?;
        let user_data_dir_fwd = user_data_dir.to_string_lossy().replace('\\', "/");
        let headless_flag = extra_args
            .iter()
            .find(|a| a.starts_with("--headless"))
            .map(|s| s.to_string())
            .unwrap_or_else(|| "--headless=new".to_string());

        let mut cmd = Command::new(exe);
        cmd.args([
            &headless_flag,
            "--remote-debugging-port=0",
            "--remote-allow-origins=*",
            &format!("--user-data-dir={user_data_dir_fwd}"),
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-gpu",
            "--disable-extensions",
            "--disable-background-networking",
            "--disable-component-update",
            "--disable-sync",
            "--metrics-recording-only",
            "--disable-default-apps",
            "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
            "--window-size=1024,768",
        ]);
        cmd.args(extra_args);
        cmd.arg("about:blank");
        cmd.env("TMP", tmp_root)
            .env("TEMP", tmp_root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        let mut child = cmd.spawn().map_err(|e| LaunchFailure {
            code: "engine_unavailable".to_string(),
            message: format!("Command::spawn failed for {exe_path}: {e}"),
            fallback_to_pure_std_attempted: false,
        })?;
        let (job, job_assigned, job_note) = JobHandle::new_for_child(&child);

        // Poll DevToolsActivePort (line 1 port, line 2 browser ws path).
        let port_file = user_data_dir.join("DevToolsActivePort");
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut parsed_port_path: Option<(u16, String)> = None;
        let mut job = job;
        while Instant::now() < deadline {
            if let Ok(status) = child.try_wait() {
                if status.is_some() {
                    let _ = child.wait();
                    break;
                }
            }
            if let Ok(content) = std::fs::read_to_string(&port_file) {
                let lines: Vec<&str> = content.lines().collect();
                if lines.len() >= 2 {
                    if let Ok(port) = lines[0].trim().parse::<u16>() {
                        if port > 0 && lines[1].trim().starts_with("/devtools/browser/") {
                            parsed_port_path = Some((port, lines[1].trim().to_string()));
                            break;
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }

        let (port, bpath) = match parsed_port_path {
            Some(v) => v,
            None => {
                let _ = child.kill();
                let _ = child.wait();
                job.close_now();
                return Err(LaunchFailure {
                    code: "engine_unavailable".to_string(),
                    message: format!("DevToolsActivePort not produced in time for {exe_path}"),
                    fallback_to_pure_std_attempted: false,
                });
            }
        };
        // Fetch /json until a page target webSocketDebuggerUrl appears.
        let mut page_ws_url: Option<String> = None;
        let mut last_json_err = String::from("none");
        let page_deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < page_deadline {
            match http_get_loopback(port, "/json", 2000) {
                Ok(body) => {
                    if let Ok(JsonValue::Array(items)) = parse_json(&body) {
                        for it in &items {
                            if it.get_str("type") == Some("page") {
                                if let Some(ws) = it.get_str("webSocketDebuggerUrl") {
                                    page_ws_url = Some(ws.to_string());
                                    break;
                                }
                            }
                        }
                    }
                }
                Err(e) => { last_json_err = e; }
            }
            if page_ws_url.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let page_ws_url = match page_ws_url {
            Some(u) => u,
            None => {
                let _ = child.kill();
                let _ = child.wait();
                job.close_now();
                return Err(LaunchFailure {
                    code: "engine_unavailable".to_string(),
                    message: format!("page target webSocketDebuggerUrl not found via /json (last error: {last_json_err})"),
                    fallback_to_pure_std_attempted: false,
                });
            }
        };

        let browser_ws_url = format!("ws://127.0.0.1:{port}{bpath}");
        Ok(Self {
            child,
            job,
            user_data_dir,
            user_data_dir_fwd,
            port,
            browser_ws_url,
            page_ws_url,
            headless_mode: headless_flag,
            job_object_assigned: job_assigned,
            job_object_note: job_note,
            closed: false,
        })
    }

    pub fn browser_get_version(&self) -> Result<JsonValue, String> {
        let mut bws = CdpClient::connect(&self.browser_ws_url, 5000)?;
        let res = bws.call("Browser.getVersion", JsonValue::Object(vec![]), 5000);
        bws.close_transport();
        res.map_err(|e| e.to_string())
    }

    /// Graceful protocol close via browser-level Browser.close, bounded wait on our Child,
    /// then close our Job handle (reaps any remaining processes in our job only).
    pub fn close_gracefully(&mut self, wait_timeout_ms: u64) -> JsonValue {
        let t0 = Instant::now();
        let browser_close_outcome = if let Ok(mut bws) = CdpClient::connect(&self.browser_ws_url, 2000) {
            let out = match bws.call("Browser.close", JsonValue::Object(vec![]), 2000) {
                Ok(v) => format!("ok: {}", v.to_json_string()),
                Err(e) => format!("browser-close-returned: {e}"),
            };
            bws.close_transport();
            out
        } else {
            "browser-ws connect failed".to_string()
        };

        let deadline = Instant::now() + Duration::from_millis(wait_timeout_ms);
        let mut exited_cleanly = false;
        while Instant::now() < deadline {
            match self.child.try_wait() {
                Ok(Some(_st)) => {
                    exited_cleanly = true;
                    break;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                Err(_) => break,
            }
        }
        let mut fallback_kill_used = false;
        if !exited_cleanly {
            if self.child.try_wait().ok().flatten().is_none() {
                fallback_kill_used = true;
                let _ = self.child.kill();
            }
            let _ = self.child.wait();
        }
        // Close our Job handle to terminate any residual renderer/utility processes in our job ONLY.
        self.job.close_now();
        self.closed = true;

        // Poll PowerShell until no LIVE chrome.exe process references this profile dir.
        let mut remaining = u32::MAX;
        let mut cim_rows = u32::MAX;
        let cleanup_deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < cleanup_deadline {
            match count_chrome_for_profile(&self.user_data_dir_fwd) {
                Ok((n, rows)) => {
                    remaining = n;
                    cim_rows = rows;
                    if n == 0 {
                        std::thread::sleep(Duration::from_millis(300));
                        if let Ok((n2, rows2)) = count_chrome_for_profile(&self.user_data_dir_fwd) {
                            remaining = n2;
                            cim_rows = rows2;
                        }
                        break;
                    }
                }
                Err(_) => {}
            }
            std::thread::sleep(Duration::from_millis(250));
        }

        JsonValue::obj(vec![
            ("browser_close_outcome", JsonValue::str(browser_close_outcome)),
            ("child_exited_within_timeout", JsonValue::Bool(exited_cleanly)),
            ("owned_child_kill_fallback_used", JsonValue::Bool(fallback_kill_used)),
            ("elapsed_ms", JsonValue::Int(t0.elapsed().as_millis() as i64)),
            ("remaining_chrome_with_profile", JsonValue::Int(remaining as i64)),
            ("remaining_cim_rows_including_exited_zombies", JsonValue::Int(cim_rows as i64)),
            ("job_object_assigned", JsonValue::Bool(self.job_object_assigned)),
        ])
    }

    /// Only for the explicit crash test on our owned child.
    pub fn kill_owned_child_only(&mut self) -> Result<i64, String> {
        let t0 = Instant::now();
        self.child
            .kill()
            .map_err(|e| format!("child.kill failed: {e}"))?;
        let _ = self.child.wait().map_err(|e| format!("child.wait failed: {e}"))?;
        self.closed = true;
        Ok(t0.elapsed().as_millis() as i64)
    }

    pub fn finalize_after_crash(&mut self) -> JsonValue {
        self.job.close_now();
        let mut remaining = u32::MAX;
        let mut cim_rows = u32::MAX;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if let Ok((n, rows)) = count_chrome_for_profile(&self.user_data_dir_fwd) {
                remaining = n;
                cim_rows = rows;
                if n == 0 {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        JsonValue::obj(vec![
            ("remaining_chrome_with_profile", JsonValue::Int(remaining as i64)),
            ("remaining_cim_rows_including_exited_zombies", JsonValue::Int(cim_rows as i64)),
        ])
    }
}

impl Drop for ChromeInstance {
    fn drop(&mut self) {
        if !self.closed {
            let _ = self.close_gracefully(1500);
        }
    }
}
