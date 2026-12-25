use tracing::{debug, error, info};

use crate::core::memory::{Process, ProcessModule};
use crate::core::offsets::{pattern, set_dynamic, signatures, skin_signatures, DynamicOffsets};

const MAX_BLOCK_SIZE: usize = 0x10_0000; // 1 MiB
const FALLBACK_SCAN_SPAN: usize = 0x400_0000; // 64 MiB

struct SigSpec<'a> {
    name: &'a str,
    pattern: Vec<Option<u8>>,
    disp_offset: usize,
    instr_len: usize,
    /// If true, the pattern matches the function prologue and the result is the match address itself
    /// (no RIP-relative decode needed).
    is_prologue: bool,
}

fn scan_module_signatures(
    process: &Process,
    module: ProcessModule,
    specs: &[SigSpec<'_>],
) -> Vec<Option<usize>> {
    let span = if module.size > 0 {
        module.size
    } else {
        FALLBACK_SCAN_SPAN
    };
    let end = module.base.saturating_add(span);
    let regions = process.query_readable_regions(module.base, end);

    let mut results = vec![None; specs.len()];
    let mut remaining = specs.len();
    let mut buffer = vec![0u8; MAX_BLOCK_SIZE];

    'regions: for (reg_start, reg_size) in regions {
        let mut offset = 0usize;
        while offset < reg_size {
            let chunk = (reg_size - offset).min(MAX_BLOCK_SIZE);
            let addr = reg_start + offset;
            if process.read_raw(addr, &mut buffer[..chunk]) {
                let slice = &buffer[..chunk];
                for (idx, spec) in specs.iter().enumerate() {
                    if results[idx].is_some() {
                        continue;
                    }
                    if let Some(m) = pattern::scan_bytes(slice, &spec.pattern) {
                        let abs_target = if spec.is_prologue {
                            Some(addr + m)
                        } else {
                            pattern::resolve_rip_relative_abs(
                                addr,
                                slice,
                                m,
                                spec.disp_offset,
                                spec.instr_len,
                            )
                        };
                        if let Some(abs_target) = abs_target {
                            if let Some(rva) = abs_target.checked_sub(module.base) {
                                results[idx] = Some(rva);
                                remaining -= 1;
                                debug!("Found '{}' offset at 0x{:X}", spec.name, rva);
                                if remaining == 0 {
                                    break 'regions;
                                }
                            }
                        }
                    }
                }
            }
            offset += chunk;
        }
    }

    results
}

/// Scans `client.dll` and `engine2.dll` and initializes `offsets::dynamic()`.
pub fn init(process: &Process, client: ProcessModule, engine: ProcessModule) -> anyhow::Result<()> {
    let client_specs = [
        SigSpec {
            name: "viewMatrix",
            pattern: pattern::parse_ida_pattern(signatures::VIEW_MATRIX)?,
            disp_offset: 3,
            instr_len: 7,
            is_prologue: false,
        },
        SigSpec {
            name: "globalVars",
            pattern: pattern::parse_ida_pattern(signatures::GLOBAL_VARS)?,
            disp_offset: 3,
            instr_len: 7,
            is_prologue: false,
        },
        SigSpec {
            name: "entityList",
            pattern: pattern::parse_ida_pattern(signatures::ENTITY_LIST)?,
            disp_offset: 3,
            instr_len: 7,
            is_prologue: false,
        },
        SigSpec {
            name: "localPlayerController",
            pattern: pattern::parse_ida_pattern(signatures::LOCAL_PLAYER_CONTROLLER)?,
            disp_offset: 3,
            instr_len: 7,
            is_prologue: false,
        },
        SigSpec {
            name: "plantedC4",
            pattern: pattern::parse_ida_pattern(signatures::PLANTED_C4)?,
            disp_offset: 3,
            instr_len: 7,
            is_prologue: false,
        },
        SigSpec {
            name: "weaponC4",
            pattern: pattern::parse_ida_pattern(signatures::WEAPON_C4)?,
            disp_offset: 3,
            instr_len: 7,
            is_prologue: false,
        },
        SigSpec {
            name: "applyEconCustomization",
            pattern: pattern::parse_ida_pattern(skin_signatures::APPLY_ECON_CUSTOMIZATION)?,
            disp_offset: 0,
            instr_len: 0,
            is_prologue: true,
        },
        SigSpec {
            name: "regenerateWeaponSkin",
            pattern: pattern::parse_ida_pattern(skin_signatures::REGENERATE_WEAPON_SKIN)?,
            disp_offset: 0,
            instr_len: 0,
            is_prologue: true,
        },
        SigSpec {
            name: "setModel",
            pattern: pattern::parse_ida_pattern(skin_signatures::SET_MODEL)?,
            disp_offset: 0,
            instr_len: 0,
            is_prologue: true,
        },
        SigSpec {
            name: "createWeaponComposite",
            pattern: pattern::parse_ida_pattern(skin_signatures::CREATE_WEAPON_COMPOSITE)?,
            disp_offset: 0,
            instr_len: 0,
            is_prologue: true,
        },
        SigSpec {
            name: "itemHasCustomVisuals",
            pattern: pattern::parse_ida_pattern(skin_signatures::ITEM_HAS_CUSTOM_VISUALS)?,
            disp_offset: 0,
            instr_len: 0,
            is_prologue: true,
        },
    ];

    let client_res = scan_module_signatures(process, client, &client_specs);

    let view_matrix = client_res[0].ok_or_else(|| {
        error!("Could not find offset for 'viewMatrix'");
        anyhow::anyhow!("Missing required offset: viewMatrix")
    })?;
    let global_vars = client_res[1].unwrap_or_else(|| {
        error!("Could not find offset for 'globalVars' (non-fatal)");
        0
    });
    let entity_list = client_res[2].ok_or_else(|| {
        error!("Could not find offset for 'entityList'");
        anyhow::anyhow!("Missing required offset: entityList")
    })?;
    let local_player_controller = client_res[3].ok_or_else(|| {
        error!("Could not find offset for 'localPlayerController'");
        anyhow::anyhow!("Missing required offset: localPlayerController")
    })?;
    let planted_c4 = client_res[4].unwrap_or_else(|| {
        error!("Could not find offset for 'plantedC4' (non-fatal)");
        0
    });
    let weapon_c4 = client_res[5].ok_or_else(|| {
        error!("Could not find offset for 'weaponC4'");
        anyhow::anyhow!("Missing required offset: weaponC4")
    })?;

    let engine_specs = [SigSpec {
        name: "buildNumber",
        pattern: pattern::parse_ida_pattern(signatures::BUILD_NUMBER)?,
        disp_offset: 2,
        instr_len: 6,
        is_prologue: false,
    }];
    let engine_res = scan_module_signatures(process, engine, &engine_specs);
    let build_number = engine_res[0].ok_or_else(|| {
        error!("Could not find offset for 'buildNumber'");
        anyhow::anyhow!("Missing required offset: buildNumber")
    })?;

    let apply_econ_customization = client_res[6].unwrap_or(0);
    let regenerate_weapon_skin = client_res[7].unwrap_or(0);
    let set_model = client_res[8].unwrap_or(0);
    let create_weapon_composite = client_res[9].unwrap_or(0);
    let item_has_custom_visuals = client_res[10].unwrap_or(0);

    let dyn_offsets = DynamicOffsets {
        entity_list,
        view_matrix,
        local_player_controller,
        global_vars,
        planted_c4,
        weapon_c4,
        build_number,
        apply_econ_customization,
        regenerate_weapon_skin,
        set_model,
        create_weapon_composite,
        item_has_custom_visuals,
    };

    let _ = set_dynamic(dyn_offsets);
    info!("Successfully dumped offsets...");
    Ok(())
}
