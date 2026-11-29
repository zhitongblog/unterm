# Unterm Design System — Liquid Obsidian

> Single source of truth for **Unterm Desktop (`unterm-app`)**, **Web Settings (`unterm-settings`)**, and **Mobile Pocket Cockpit (`unterm-settings/assets/mobile`)**.
> Every UI change across all three surfaces MUST conform to this specification.

---

## 1. Visual Thesis (3-Second Memory)

**"Liquid Obsidian — A machined smoked-glass instrument for humans and AI agents."**

When someone opens Unterm for the first time, it should feel like a flagship macOS/Windows native instrument (Arc's inset breathing canvas + Apple's translucent vibrancy + Linear's precision restraint):
- **Never flat edge-to-edge grey boxes.** The terminal lives inside an **inset rounded floating obsidian canvas** with breathing margin, crisp `1px` specular top highlight, and real depth separation from the recessed smoked-glass shell.
- **Quiet by default, luminous when an AI agent needs you.** Zero visual clutter when coding alone; when Claude Code, Codex, or Agy is working or waiting for approval, a calm **Dynamic Island** capsule in the top bar and a soft amber aura in the sidebar surface the exact signal without shouting.

---

## 2. Surface Elevation System (4 Tiers — Cross-Platform Parity)

All three surfaces share the exact same 4-tier depth hierarchy. Never invent ad-hoc hex colors outside these tokens.

| Tier | Token | Dark Value (Liquid Obsidian) | Light Value (Porcelain Glass) | Role & Material |
|---|---|---|---|---|
| **0 · Shell** | `surface.shell` | `#0F1116` (macOS vibrancy / Windows Mica Alt translucent base) | `#ECEEF2` | Outer window chrome, title bar, recessed sidebar backdrop |
| **1 · Canvas** | `surface.canvas` | `#0B0D11` | `#FAFBFC` | **Inset floating terminal canvas** (`radius: 10–12pt`, `margin: 6pt`, `1px` outer border `rgba(255,255,255,0.07)`) |
| **2 · Elevated** | `surface.elevated` | `#171A22` (`rgba(23,26,34,0.92)`) | `#FFFFFF` | Dynamic Island pill, Command Palette, floating action bars, Settings cards (`1px` top specular highlight `rgba(255,255,255,0.10)` + soft drop shadow) |
| **3 · Scrim** | `surface.scrim` | `rgba(4, 6, 10, 0.48)` | `rgba(15, 23, 42, 0.24)` | Backdrop dim behind modal overlays (Palette, Confirm, QR) |

### Hairline Borders & Specular Edges
- `border.subtle`: `rgba(255, 255, 255, 0.06)` (sidebar dividers, inactive panes)
- `border.specular`: `rgba(255, 255, 255, 0.11)` (top edge of inset canvas, elevated cards, Dynamic Island)
- `border.focus`: `rgba(232, 179, 75, 0.45)` (focused pane or active input dock)

---

## 3. Color Semantics (Restrained & Meaningful)

- **Primary Ink**: `#F2F4F8` (canvas), `#D8DCE6` (chrome labels)
- **Secondary Ink**: `#8B92A2` (subtitles, metadata, inactive icons)
- **Muted Ink**: `#5C6373` (shortcuts, dividers, placeholders)
- **Brand Signature Accent (Warm Amber)**: `#E8B34B` — reserved exclusively for **active focus, cursor, and AI waiting-for-approval attention**.
- **Semantic Status Colors**:
  - `status.running`: `#60A5FA` (calm sapphire blue — agent executing)
  - `status.waiting`: `#E8B34B` (warm amber — needs human decision)
  - `status.success`: `#34D399` (clean emerald — exit 0 / connected / passed)
  - `status.danger`: `#F87171` (restrained coral red — exit != 0 / high-risk / error)

**Explicit Anti-Slop Ban**:
- NO purple/cyan radial background blobs or neon glow rings (eliminate old Web Settings `.cockpit-hero::after` gradient rings).
- NO uncalibrated primary blue `#3b82f6` debugging styles (eliminate old Mobile CSS palette).
- NO mixed `中文 (English)` parenthetical UI labels or random colorful emojis in native menus.

---

## 4. Typography & Spatial Scale

### Fonts
- **UI Chrome**: Native system sans (`SF Pro Text` on macOS, `Segoe UI Variable` on Windows, `Inter` fallback) with `tabular-nums` on all metrics, costs, timestamps, and counts.
- **Terminal & Code**: `JetBrains Mono` / user-configured monospace with ligatures and strict CJK baseline alignment.

### Type Scale
- `title`: `13pt` Medium (top bar breadcrumb, section titles)
- `body`: `12pt` Regular (sidebar tab titles, settings labels, line-height `1.35`)
- `caption`: `10.5pt` Regular (sidebar subtitles, status bar, muted hints)
- `keycap`: `10pt` Mono Medium inside `1px` hairline rounded pills (`radius: 4pt`, `padding: 1pt 5pt`)

### Geometry & Radii
- Inset Floating Canvas: `margin: 0 6pt 6pt 6pt` (or `6pt` when sidebar is collapsed), `corner_radius: 10pt`
- Dynamic Island / Pill Capsules: `corner_radius: 999pt` (full pill), `height: 24pt`
- Cards / Palette / Modals: `corner_radius: 12pt`, inner row radius `6pt`
- Sidebar Default Width: `200pt` (min `164pt`, collapsed icon rail `44pt`)
- Top Bar Height: `36pt` (centered cleanly on macOS traffic lights & Windows custom chrome)
- Status Bar Height: `24pt` (whisper-quiet, integrated into the bottom shell rim)

---

## 5. Desktop Native Architecture (`unterm-app`)

### 5.1 Inset Floating Canvas
- The active terminal viewport (and split-pane grid) sits inside a rounded `#0B0D11` container inset inside the `#0F1116` smoked-glass shell with a `1px` specular border (`rgba(255,255,255,0.08)`).
- Split pane dividers are `1px` `border.subtle`; the focused pane shows a subtle top specular accent rather than harsh thick borders.

### 5.2 Dynamic Island Top Bar (`topbar.rs`)
- **Left**: macOS traffic lights (or clean wordmark on Windows/Linux) + compact Sidebar Toggle + clickable `Project / Branch` breadcrumb.
- **Center (Dynamic Island)**: Hidden when no AI agent is active (pure quiet). When an agent is running or waiting for approval, a smoked-glass pill (`#171A22`, `1px` specular rim) surfaces smoothly: `● Claude Code · Waiting for review · 14s`. Clicking jumps straight to that pane/inbox.
- **Right**: Strictly **3 monochrome icon buttons** (`Split`, `Command Palette ⌘K`, `Settings ⌘,`) + subtle quick-menu chevron. Every icon shows a delayed (`350ms`) native tooltip with label + shortcut keycap.

### 5.3 Smoked-Glass Sidebar (`sidebar.rs`)
- Translucent recessed surface (`surface.shell`), `200pt` default width.
- Clean uppercase section headers (`UNTERM`, `API-CORE`) in `10pt` tracked muted ink.
- 2-line tab rows (`title` + muted `cwd / command / duration`), `6pt` rounded hover/active fill, `2.5pt` rounded amber pill on the left edge of the active tab, soft breathing status dot for live AI sessions.
- Clean footer: primary `+ New Tab` button + compact shell picker icon.

### 5.4 Whisper-Quiet Status Bar (`statusbar.rs`)
- Eliminate `key:value` tmux dumps (`120x31`, `capture:exclude`, `theme:standard` hidden unless actively triggered).
- **Left**: `zsh` · `~/code/unterm` · `main *2` (separated by quiet `·` dots, zero pipe tables).
- **Right**: `● Proxy` (only colored when ON) · `$1.42 / $10` (daily budget pill when configured) · `2 Agents` (clickable to open Cockpit/Telemetry).

### 5.5 Raycast-Grade Command Palette (`palette.rs`)
- Backdrop scrim (`surface.scrim`) + elevated `12pt` rounded panel with `1px` top specular border.
- Grouped sections with subtle headers, monochrome vector glyphs (no random emojis), clean single-language labels (strictly following active locale), right-aligned **Keycap shortcut badges**, and a crisp bottom footer bar (`↵ Run · ↑↓ Navigate · Esc Close`).
- Theme Picker previews themes live as you move ↑/↓ before pressing Enter.

### 5.6 Structured Command Blocks (OSC 133)
- Never box every command in heavy borders. Instead, render a refined `2px` vertical left rail (emerald for exit 0, coral red for non-zero, warm amber for active AI block) and a subtle `2%` surface tint + top-right frosted micro-toolbar (`Copy · Ask AI · Re-run`) on hover.

---

## 6. Web Settings Redesign (`unterm-settings`)

- **100% Liquid Obsidian Visual Parity**: Matches desktop dark/light tokens, glass elevation, and typography. Remove diagnostic PID/Port/curl blocks from the landing view.
- **16 Tabs Consolidated into 5 Clear Groups**:
  1. **Appearance & Terminal** (visual theme swatches, font/size live preview, cursor, default shell, scrollback, language)
  2. **AI & MCP** (installed AI agent connection cards, 3-tier Autonomy visual cards, Prompt Template editor, Daily Cost Budget)
  3. **Network & Proxy** (auto/manual proxy switch, Clash node latency & selector)
  4. **Pocket Mobile** (toggle, centered high-contrast QR + pairing code, paired devices)
  5. **Advanced & Diagnostics** (PID/ports, compatibility, providers, recordings, reference, updates)

---

## 7. Mobile Pocket Cockpit (`unterm-settings/assets/mobile`)

- **Same Liquid Obsidian Palette**: `#0B0D11` terminal canvas, `#151820` smoked-glass cards, `#E8B34B` warm amber primary waiting highlights, `44px` minimum touch targets.
- **ANSI-Aware Terminal View**: Crisp monospace output with color preservation + frosted glass bottom touch keybar (`Enter`, `y`, `n`, `Ctrl+C`, `Esc`, `Tab`, `↑`, `↓`) and floating input dock.

---

## 8. Brand Mark — Twin Glass Panes (Logo 9 · Locked)

- **Symbol**: Two overlapping translucent smoked-obsidian rounded panes (back pane offset upper-right, front pane centered with `1px` specular platinum-silver rim) + a single precision-cut **warm amber cursor bar (`#E8B34B`)** in the lower-left of the front pane.
- **Rationale**: Directly mirrors the inset floating canvas and multi-pane orchestration of the Liquid Obsidian UI, while staying razor-sharp from `1024px` macOS Squircle down to `16px` favicon and monochrome menu-bar template icons.
- **Asset Targets**: `assets/icon/unterm-icon.svg`, `assets/icon/unterm-icon-small.svg`, `assets/windows/terminal.ico`, `unterm-settings/assets/settings/logo.svg`, `web/public/assets/icon.svg` (+ regenerated PNG/ICNS).

---

## 9. Core Interaction Flows & Cross-Platform Parity

### 9.1 Multi-Pane Split Mode
- All split panes live inside the single inset rounded obsidian canvas (`#0B0D11`), separated by `1px` `border.subtle` dividers.
- **Focus Clarity**: The focused pane gets a subtle `1px` warm-amber top specular edge (`rgba(232,179,75,0.55)`) and full brightness; inactive panes dim gently (~10–12%) so focus is unmistakable without harsh colored boxes.
- **Micro-Header**: Each split pane shows a whisper-quiet top-right pill (`claude-code · main`, `cargo test`) on hover or when >1 pane is open.

### 9.2 Cross-Platform Chrome Parity (macOS · Windows 11 · Linux)
- **macOS**: Native transparent titlebar + AppKit traffic lights (`36pt` bar) + `NSVisualEffectView` smoked vibrancy shell.
- **Windows 11**: Native `Mica Alt` smoked shell (`win_chrome.rs`), Twin Glass Panes mini mark + `Unterm` on left, centered Dynamic Island, crisp Fluent-style Minimize/Maximize/Close buttons on far right, `Segoe UI Variable` chrome font.
- **Linux (Wayland/X11)**: Matching `#101216` smoked shell, clean custom window controls, identical inset rounded canvas and Dynamic Island.

### 9.3 New Tab / Workspace & Command Palette
- Triggered by `+`, `⌘T` / `Ctrl+Shift+T`, or `⌘K` / `Ctrl+Shift+P`.
- Uses `surface.scrim` (`rgba(4,6,10,0.52)`) + centered `14pt` rounded elevated modal (`#161922`, `1px` top specular rim).
- Top filter pills (`All`, `New Tab`, `AI`, `Workspaces`), uppercase section headers, monochrome vector glyphs, right-aligned hardware **Keycaps**, and bottom shortcut hint bar (`↵ Open · ⌥↵ Open in Split · Esc Close`).

### 9.4 Screenshot, Region Capture & Scrollshot
- **Floating Capture HUD Pill** (top-center, `#171A22`, `1px` specular rim): segmented mode switch (`Region`, `Window`, `Scrollshot PNG`) + `Hide Unterm` eye toggle + close `×`.
- **Region Frame**: `1px` warm-amber corner brackets + tabular dimension readout (`1280 × 720 · 2x`).
- **Post-Capture Toast Card** (bottom-right, auto-dismiss 5s): mini thumbnail + `"Copied to clipboard"` + compact `Feed to AI` (amber) & `Open File` buttons.

### 9.5 Network Proxy & Clash Node Popover
- Clicking `● Proxy · HK-01` in the bottom status bar opens an **anchored smoked-glass popover** (`340pt` wide, `#161922`, `14pt` radius) right above the pill — zero browser jump.
- Contains master ON/OFF switch, `Auto / Manual` segmented control, live endpoint reachability dot, scrollable Clash node list with tabular latency badges (`28 ms` emerald / `148 ms` amber), and bottom `Speedtest` + `Apply to Current Pane` + `Full Settings` actions.

---

## 10. Motion & Accessibility Rules

- **Durations**: `90ms` micro-hover/press, `140ms` panel/island enter-exit (`cubic-bezier(0.22, 1, 0.36, 1)`), strictly disabled when OS `reduce_motion()` is enabled.
- **No `transition: all`** in CSS — always animate explicit properties (`opacity`, `transform`, `border-color`, `background-color`).
- **Contrast**: Minimum `4.5:1` for body text, `3:1` for UI chrome and status indicators.
