use std::sync::mpsc;
use std::time::Duration;

use serde::Deserialize;
use tracing::{info, warn};

/// Compatibility revision checked against remote `.github/status.json`.
/// This is intentionally independent from the Cargo package semver version.
pub const CURRENT_VERSION: i32 = 122;
pub const REPO_URL: &str = "https://github.com/kdkdamls4-boop/cs2-external-esp";
pub const STATUS_URL: &str =
    "https://raw.githubusercontent.com/kdkdamls4-boop/cs2-external-esp/main/.github/status.json";

const MAX_STATUS_BODY_BYTES: u64 = 64 * 1024;
const MAX_NOTICE_CHARS: usize = 500;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const GLOBAL_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Default, Deserialize)]
pub struct StatusVersion {
    #[serde(default)]
    pub current: i32,
    #[serde(default)]
    pub minimum: i32,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RawStatusResponse {
    #[serde(rename = "unsafe", default)]
    pub is_unsafe: bool,
    #[serde(default)]
    pub notice: String,
    #[serde(default)]
    pub version: StatusVersion,
}

#[derive(Debug, Clone, Default)]
pub struct Status {
    pub is_unsafe: bool,
    pub notice: String,
    pub version_current: i32,
    pub version_minimum: i32,
}

impl From<RawStatusResponse> for Status {
    fn from(raw: RawStatusResponse) -> Self {
        Self {
            is_unsafe: raw.is_unsafe,
            notice: raw.notice,
            version_current: raw.version.current,
            version_minimum: raw.version.minimum,
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum StatusKind {
    UpToDate,
    UpdateAvailable,
    OutOfDate,
    Unsafe,
    UnknownRemoteVersion,
    VersionMismatch,
}

/// Classifies remote `status.json` relative to `current_version`.
pub fn classify_status(status: &Status, current_version: i32) -> StatusKind {
    if status.is_unsafe {
        StatusKind::Unsafe
    } else if status.version_minimum > 0 && current_version < status.version_minimum {
        StatusKind::OutOfDate
    } else if status.version_current <= 0 {
        StatusKind::UnknownRemoteVersion
    } else if status.version_current > current_version {
        StatusKind::UpdateAvailable
    } else if status.version_current != current_version {
        StatusKind::VersionMismatch
    } else {
        StatusKind::UpToDate
    }
}

fn sanitize_notice(notice: &str, allow_newlines: bool) -> String {
    let mut out = String::with_capacity(notice.len());
    let mut chars = notice.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if matches!(chars.peek(), Some('[')) {
                chars.next();
                for seq_c in chars.by_ref() {
                    if ('@'..='~').contains(&seq_c) {
                        break;
                    }
                }
            }
            continue;
        }
        if c == '\0' {
            continue;
        }
        if c == '\n' || c == '\t' {
            if allow_newlines {
                out.push(c);
            } else {
                out.push(' ');
            }
            continue;
        }
        if c.is_control() {
            continue;
        }
        out.push(c);
    }
    out
}

fn truncate_notice(notice: &str, max_chars: usize) -> String {
    let mut chars = notice.chars();
    let truncated: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{truncated}...")
    } else {
        truncated
    }
}

/// Fetches remote `status.json` using `ureq` v3 with strict connect/global timeouts
/// and a 64 KiB response size cap.
pub fn fetch_status() -> anyhow::Result<Status> {
    info!("Checking for updates...");

    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_global(Some(GLOBAL_TIMEOUT))
        .https_only(true)
        .max_redirects(3)
        .user_agent(concat!(
            env!("CARGO_PKG_NAME"),
            "/",
            env!("CARGO_PKG_VERSION")
        ))
        .build();
    let agent = config.new_agent();

    let mut response = agent.get(STATUS_URL).call()?;
    let raw: RawStatusResponse = response
        .body_mut()
        .with_config()
        .limit(MAX_STATUS_BODY_BYTES)
        .read_json()?;
    let status = Status::from(raw);

    match classify_status(&status, CURRENT_VERSION) {
        StatusKind::Unsafe => {
            warn!(
                "This application has been marked as \"Unsafe\" to use, proceeding is not recommended"
            );
        }
        StatusKind::OutOfDate => {
            warn!("This application is \"Out Of Date\", and might not work as expected");
        }
        StatusKind::UnknownRemoteVersion => {
            warn!(
                "Remote status did not report a valid version number (current={CURRENT_VERSION})"
            );
        }
        StatusKind::UpdateAvailable => {
            warn!(
                "Newer version available: current={CURRENT_VERSION}, remote={}",
                status.version_current
            );
        }
        StatusKind::VersionMismatch => {
            warn!(
                "Version mismatch detected: current={CURRENT_VERSION}, remote={}",
                status.version_current
            );
        }
        StatusKind::UpToDate => {}
    }

    let clean_notice = truncate_notice(&sanitize_notice(&status.notice, false), MAX_NOTICE_CHARS);
    if !clean_notice.is_empty() {
        warn!("Developer notice: {clean_notice}");
    }

    info!("Successfully initialized updater...");
    Ok(status)
}

/// Runs `fetch_status()` on a background thread and returns a receiver for the result.
pub fn spawn_status_check() -> mpsc::Receiver<anyhow::Result<Status>> {
    let (tx, rx) = mpsc::channel();
    if let Err(err) = std::thread::Builder::new()
        .name("updater-check".to_owned())
        .spawn(move || {
            let result = fetch_status();
            let _ = tx.send(result);
        })
    {
        warn!("Failed to spawn updater thread: {err}");
    }
    rx
}

#[cfg(windows)]
pub fn confirm_if_risky(status: &Status) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO,
    };

    let (title, lead, flags) = match classify_status(status, CURRENT_VERSION) {
        StatusKind::Unsafe => (
            "Unsafe | Warning",
            "This application has been marked as \"Unsafe\" to use, it is not recommended to proceed.\nDo you want to continue?",
            MB_ICONWARNING | MB_YESNO | MB_DEFBUTTON2 | MB_TOPMOST | MB_SETFOREGROUND,
        ),
        StatusKind::OutOfDate => (
            "Out Of Date | Warning",
            "This application is \"out-of-date\", and might not work as expected.\nDo you want to continue?",
            MB_ICONWARNING | MB_YESNO | MB_TOPMOST | MB_SETFOREGROUND,
        ),
        _ => return true,
    };

    let clean_notice = truncate_notice(&sanitize_notice(&status.notice, true), MAX_NOTICE_CHARS);
    let notice_block = if !clean_notice.is_empty() {
        format!("\n\nNotice: {clean_notice}")
    } else {
        String::new()
    };
    let body = format!("{lead}{notice_block}\n\nRepository: {REPO_URL}");

    let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let body_w: Vec<u16> = body.encode_utf16().chain(std::iter::once(0)).collect();

    let result = unsafe {
        MessageBoxW(
            None,
            PCWSTR(body_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            flags,
        )
    };

    if result != IDYES {
        warn!("User chose to exit after updater warning");
        return false;
    }

    warn!("User chose to continue despite updater warning");
    true
}

#[cfg(not(windows))]
pub fn confirm_if_risky(_status: &Status) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_status_json_schema() {
        let json = r#"{
            "unsafe": false,
            "notice": "Test notice",
            "version": {
                "current": 122,
                "minimum": 120
            }
        }"#;
        let raw: RawStatusResponse = serde_json::from_str(json).unwrap();
        let status = Status::from(raw);
        assert!(!status.is_unsafe);
        assert_eq!(status.notice, "Test notice");
        assert_eq!(status.version_current, 122);
        assert_eq!(status.version_minimum, 120);
        assert_eq!(classify_status(&status, 122), StatusKind::UpToDate);
    }

    #[test]
    fn parses_empty_status_json_defaults() {
        let raw: RawStatusResponse = serde_json::from_str("{}").unwrap();
        let status = Status::from(raw);
        assert!(!status.is_unsafe);
        assert!(status.notice.is_empty());
        assert_eq!(status.version_current, 0);
        assert_eq!(status.version_minimum, 0);
        assert_eq!(
            classify_status(&status, CURRENT_VERSION),
            StatusKind::UnknownRemoteVersion
        );
    }

    #[test]
    fn parses_unsafe_status_flag() {
        let json = r#"{ "unsafe": true, "notice": "Detected", "version": { "current": 122, "minimum": 100 } }"#;
        let status = Status::from(serde_json::from_str::<RawStatusResponse>(json).unwrap());
        assert!(status.is_unsafe);
        assert_eq!(classify_status(&status, 122), StatusKind::Unsafe);
    }

    #[test]
    fn classifies_all_status_branches() {
        let make = |is_unsafe, current, minimum| Status {
            is_unsafe,
            notice: String::new(),
            version_current: current,
            version_minimum: minimum,
        };
        assert_eq!(
            classify_status(&make(true, 122, 120), 122),
            StatusKind::Unsafe
        );
        assert_eq!(
            classify_status(&make(false, 130, 125), 122),
            StatusKind::OutOfDate
        );
        assert_eq!(
            classify_status(&make(false, 0, 0), 122),
            StatusKind::UnknownRemoteVersion
        );
        assert_eq!(
            classify_status(&make(false, 125, 120), 122),
            StatusKind::UpdateAvailable
        );
        assert_eq!(
            classify_status(&make(false, 120, 100), 122),
            StatusKind::VersionMismatch
        );
        assert_eq!(
            classify_status(&make(false, 122, 120), 122),
            StatusKind::UpToDate
        );
    }

    #[test]
    fn truncates_long_notice_safely_on_utf8() {
        let s = "абвгдеёж";
        assert_eq!(truncate_notice(s, 4), "абвг...");
        assert_eq!(truncate_notice(s, 20), s);
    }

    #[test]
    fn rejects_invalid_status_json() {
        assert!(serde_json::from_str::<RawStatusResponse>(r#"{"notice": 123}"#).is_err());
    }

    #[test]
    fn sanitizes_notice_control_and_ansi_sequences() {
        let raw = "Hello\x00 \x1b[31mWorld\x1b[0m\r\nLine\t2\x07!";
        assert_eq!(sanitize_notice(raw, true), "Hello World\nLine\t2!");
        assert_eq!(sanitize_notice(raw, false), "Hello World Line 2!");
    }
}
