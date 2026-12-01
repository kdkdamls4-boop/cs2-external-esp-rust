use std::time::Duration;

use serde::Deserialize;
use tracing::{info, warn};

pub const CURRENT_VERSION: i32 = 122;
pub const REPO_URL: &str = "https://github.com/kdkdamls4-boop/cs2-external-esp-rust";
pub const STATUS_URL: &str =
    "https://raw.githubusercontent.com/kdkdamls4-boop/cs2-external-esp-rust/main/.github/status.json";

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

/// Fetches remote `status.json` using `ureq` v3 with a 10s global timeout.
pub fn fetch_status() -> anyhow::Result<Status> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .https_only(true)
        .max_redirects(3)
        .user_agent("cs2-external-esp-rust/2.0")
        .build();
    let agent = config.new_agent();

    let raw: RawStatusResponse = agent.get(STATUS_URL).call()?.body_mut().read_json()?;
    let status = Status::from(raw);

    if status.is_unsafe {
        warn!("This application has been marked as \"Unsafe\" to use, proceeding is not recommended");
    } else if CURRENT_VERSION < status.version_minimum {
        warn!("This application is \"Out Of Date\", and might not work as expected");
    } else if status.version_current > CURRENT_VERSION {
        warn!(
            "Newer version available: current={}, remote={}",
            CURRENT_VERSION, status.version_current
        );
    } else if status.version_current != CURRENT_VERSION {
        warn!(
            "Version mismatch detected: current={}, remote={}",
            CURRENT_VERSION, status.version_current
        );
    }

    if !status.notice.is_empty() {
        warn!("Developer notice: {}", status.notice);
    }

    info!("Successfully initialized updater...");
    Ok(status)
}

#[cfg(windows)]
pub fn confirm_if_risky(status: &Status) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, IDYES, MB_ICONWARNING, MB_YESNO};

    let (title, body) = if status.is_unsafe {
        (
            "Unsafe | Warning",
            "This application has been marked as \"Unsafe\" to use, its not recommended to proceed.\nDo you want to continue?\n\nRepository: https://github.com/kdkdamls4-boop/cs2-external-esp-rust",
        )
    } else if CURRENT_VERSION < status.version_minimum {
        (
            "Out Of Date | Warning",
            "This application is \"out-of-date\", and might not work as expected.\nDo you want to continue?\n\nRepository: https://github.com/kdkdamls4-boop/cs2-external-esp-rust",
        )
    } else {
        return true;
    };

    let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let body_w: Vec<u16> = body.encode_utf16().chain(std::iter::once(0)).collect();

    let result = unsafe {
        MessageBoxW(
            None,
            PCWSTR(body_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            MB_ICONWARNING | MB_YESNO,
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
    }
}
