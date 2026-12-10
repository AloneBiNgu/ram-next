# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

(Tauri 2 desktop shell on Windows; the UI is a WebView2 web surface.)

## Stack
Tauri 2 + Svelte 5 + Vite + TypeScript, Rust core crate `ram-core`. Chosen by the owner after the measured comparison in `.local/factory/ram-rewrite/stack/report.html`.

## Users
Two audiences with equal priority:
- Multi-account operators: run 10 to 100+ Roblox accounts for farming, AFK and trading, keep the app open all day beside many Roblox clients, act on accounts in bulk.
- Regular players with a few alt accounts who want to switch and join quickly.

## Product Purpose
RAM Next is a rewrite of ic3w0lf22/Roblox-Account-Manager: keep many Roblox accounts in one encrypted place and launch any of them into a chosen place, server or VIP server without logging in and out. Success: every upstream feature still works, and the owner of many accounts can see and control all of them from one screen.

## Positioning
- An operations console: one screen shows which accounts are in game, which client is eating CPU/RAM, and which cookie has died.
- Light: closed to tray it holds about 5 MB and never slows the Roblox clients.
- Automation built in: relaunch, per-group schedules, upstream-compatible Nexus and Web API.
- Safe by default: encrypted store, Web API off and localhost-only, cookies never shown without intent.

## Operating Context
Windows 11 desktop, beside several RobloxPlayerBeta windows. Long sessions; the app often sits in the tray. Upstream users bring an existing `AccountData.json` (imported one way). Roblox endpoints, login pages and the roblox-player protocol are the external contract.

## Capabilities and Constraints
- Full parity with upstream 3.6.1 (catalogue: `.local/factory/ram-rewrite/parity-spec.md`) plus: live dashboard, per-client resource limits, group scheduler, bulk checks, compatible Web API, tray, hotkeys, Ctrl+K command palette.
- Familiar upstream workflow stays: select account(s) → PlaceId/JobId → Join; right-click account menu; drag accounts between groups.
- Dense lists: many accounts visible at once, no large cards for the account list.
- Fully keyboard operable.
- Streamer mode: hide usernames and avatars for recording.
- UI languages: Vietnamese and English, switchable at runtime.
- Multi-Roblox off by default (upstream's Byfron caution).
- Undecided: auto-update via GitHub Releases (repo URL not yet given).

## Brand Commitments
Name: RAM Next. No logo or brand assets yet.

## Evidence on Hand
No screenshots, users or testimonials of RAM Next exist. Upstream screenshots (`Images/*.png` in the upstream repo) are the old look, evidence only.

## Product Principles
1. State over chrome: the most important thing on screen is the live state of each account and client.
2. Bulk first, single as a special case: every action works on a selection.
3. Never cost the game: the manager must stay lighter than one Roblox client by a wide margin.
4. Safe by default, powerful on purpose: dangerous capabilities are opt-in and visible.
5. Upstream users feel at home within a minute.

## Accessibility & Inclusion
Full keyboard operation; Vietnamese and English copy.
