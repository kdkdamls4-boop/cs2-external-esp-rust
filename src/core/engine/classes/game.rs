use crate::core::engine::types::ViewMatrix;
#[cfg(windows)]
use crate::core::memory::Process;
#[cfg(windows)]
use crate::core::offsets;

#[derive(Debug, Default, Copy, Clone)]
pub struct GameState {
    pub view_matrix: ViewMatrix,
    pub entity_list: usize,
    pub list_entry: usize,
}

#[cfg(windows)]
impl GameState {
    pub fn update_matrix(&mut self, process: &Process, client_base: usize) -> bool {
        let Some(dyn_off) = offsets::dynamic() else {
            return false;
        };
        if let Some(mat) = process.read_pod::<ViewMatrix>(client_base + dyn_off.view_matrix) {
            self.view_matrix = mat;
            true
        } else {
            false
        }
    }

    pub fn update_entity_list(&mut self, process: &Process, client_base: usize) -> bool {
        let Some(dyn_off) = offsets::dynamic() else {
            return false;
        };
        let entity_list = process
            .read_ptr(client_base + dyn_off.entity_list)
            .unwrap_or(0);
        let list_entry = if entity_list != 0 {
            process.read_ptr(entity_list + 0x10).unwrap_or(0)
        } else {
            0
        };
        self.entity_list = entity_list;
        self.list_entry = list_entry;
        entity_list != 0 && list_entry != 0
    }
}
