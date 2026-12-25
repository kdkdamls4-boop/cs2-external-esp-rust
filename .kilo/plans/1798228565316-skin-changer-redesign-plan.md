# Plan: Fix Skinchanger Crash on Team Join / Weapon Spawn

## Problem Statement
When a player joins a team, respawns, or weapons are re-allocated in CS2, the skinchanger routine in `src/core/engine/skinchanger.rs` attempts to access weapon services, handles, and entity pointers (`m_pWeaponServices`, `m_hMyWeapons`, `item_view`) that may be uninitialized, stale, or freed during entity list recreation, causing an immediate crash.

## Objectives
- Guard all weapon service and entity handle reads in `skinchanger.rs` against null pointers, uninitialized states, and entity lifecycle changes during team join/spawn events.
- Add defensive checks around `m_pWeaponServices` and entity resolution.
- Ensure `invoke_regen` and attribute writing gracefully return early if pointers are invalid.

## Affected Files
- `src/core/engine/skinchanger.rs`

## Step-by-Step Implementation Tasks
1. **Validate Weapon Services Pointer**:
   - In `skinchanger.rs`, check that `services != 0` and `data != 0` before looping over `m_hMyWeapons`.
2. **Safe Entity Resolution**:
   - Ensure `resolve_entity` handles out-of-bounds or zero handles safely without panicking or triggering unmapped memory access.
3. **Defensive Checks in `apply_weapon` / `invoke_regen`**:
   - Verify `item_view != 0` and `weapon != 0` before applying custom paint kits and attributes.
4. **Validation & Testing**:
   - Compile with `cargo build --release` and verify stability during team joins.
