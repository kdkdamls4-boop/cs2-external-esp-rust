#[cfg(windows)]
use crate::core::memory::Process;
#[cfg(windows)]
use crate::core::offsets;

#[repr(u8)]
#[derive(Debug, Default, Copy, Clone, PartialEq, Eq)]
pub enum ObserverMode {
    #[default]
    Alive = 0,
    Unknown = 1,
    First = 2,
    Third = 3,
    Free = 4,
}

impl ObserverMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Alive,
            1 => Self::Unknown,
            2 => Self::First,
            3 => Self::Third,
            4 => Self::Free,
            _ => Self::Unknown,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Alive => "Self",
            Self::Unknown => "1",
            Self::First => "First person",
            Self::Third => "Third person",
            Self::Free => "Free Roam",
        }
    }
}

#[derive(Debug, Default, Copy, Clone)]
pub struct ObserverServices {
    pub target: i32,
    pub mode: ObserverMode,
}

#[cfg(windows)]
impl ObserverServices {
    pub fn read(process: &Process, pawn_addr: usize) -> Option<Self> {
        let addr = process.read_ptr(pawn_addr + offsets::pawn::m_pObserverServices)?;
        if addr == 0 {
            return None;
        }
        let mode_raw = process
            .read_pod::<u8>(addr + offsets::observer_services::m_iObserverMode)
            .unwrap_or(0);
        let target = process
            .read_pod::<i32>(addr + offsets::observer_services::m_hObserverTarget)
            .unwrap_or(0);
        Some(Self {
            target,
            mode: ObserverMode::from_u8(mode_raw),
        })
    }
}
