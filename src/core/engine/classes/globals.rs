use arrayvec::ArrayString;

#[cfg(windows)]
use crate::core::memory::Process;
#[cfg(windows)]
use crate::core::offsets;

#[derive(Debug, Default, Clone)]
pub struct GlobalsState {
    pub current_time: i32,
    pub max_clients: i32,
    pub in_match: bool,
    pub map_name: ArrayString<64>,
}

#[cfg(windows)]
impl GlobalsState {
    pub fn update(&mut self, process: &Process, client_base: usize) -> bool {
        let Some(dyn_off) = offsets::dynamic() else {
            return false;
        };
        if dyn_off.global_vars == 0 {
            return false;
        }
        let Some(addr) = process.read_ptr(client_base + dyn_off.global_vars) else {
            return false;
        };
        if addr == 0 {
            return false;
        }

        self.current_time = process
            .read_pod::<i32>(addr + offsets::global::currentTime)
            .unwrap_or(0);
        self.max_clients = process
            .read_pod::<i32>(addr + offsets::global::maxClients)
            .unwrap_or(0);
        self.in_match = self.max_clients > 1;

        if let Some(map_ptr) = process.read_ptr(addr + offsets::global::currentMapName) {
            if let Some(name) = process.read_cstr::<64>(map_ptr) {
                self.map_name = name;
            }
        }
        true
    }
}
