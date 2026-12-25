# Plan: Redesign SkinManager UI in CS2 External ESP Rust

## User Request
Redesign the `SkinManager` (`render_skins_tab` in `src/gui/menu/mod.rs`) for a more modern, polished, and sleek look.

## Context & Objectives
- The current `SkinManager` (`render_skins_tab`) features basic labels, combo boxes, sliders, and a grid/list of skins with search and preset color pickers.
- Goals for modern design using `egui`:
  - Better visual hierarchy with cards/panels for weapon customization.
  - Enhanced weapon selection tabs/grid instead of a basic dropdown.
  - Sleeker preview cards with thumbnail or icon representations (via `SkinImageCache`).
  - Improved sliders, drag values, and status badges (e.g., Factory New, StatTrak, etc.).
  - Cleaner layout with distinct sections: Global Settings, Weapon & Skin Picker, Customization (Wear, Seed, StatTrak/Nametag if supported, Custom Colors).

## File to Modify
- `src/gui/menu/mod.rs` (specifically `render_skins_tab` and helper rendering functions around it).

## Step-by-Step Implementation Plan
1. **Refactor Layout Structure**:
   - Split the skin configuration interface into two clear columns or well-separated cards (Left: Weapon selection & Search/Skin Grid, Right: Active Weapon Skin Details, Wear/Seed sliders, Custom Color selector, and Global Skinchanger Master Switch).
2. **Modernize Controls**:
   - Use custom frames / rounded background cards (`egui::Frame::group` or styled panels) with padding and subtle borders matching the dark/neon theme.
   - Improve weapon selector with a searchable grid or sidebar list of popular weapons with icons or clean badges.
   - Enhance skin grid/cards with hover effects, selection highlights, and preview support.
3. **Verification**:
   - Run `cargo check` / `cargo build` to ensure all egui bindings and state references compile cleanly.
