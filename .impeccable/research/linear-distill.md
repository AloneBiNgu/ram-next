# Linear distilled for RAM Next (canon v2)

Research date 2026-12-10. Goal: learn Linear's UI decisions and restate them as checkable values for the owner's chosen Canon mock (`.impeccable/mocks/decision/canon.html`). Nothing here copies Linear code, assets, icons, logo or name.

## Evidence key

Screenshots live in `.impeccable/research/linear/`. Each line below cites one of these keys.

| Key | Source | What it is |
|---|---|---|
| **H** | https://linear.app/ hero, `home-hero-app.png`, `home-hero-inbox-triage.png` | The hero is live DOM, not a picture. Values were read with `getComputedStyle` in headless Chromium. Caveat: the hero wrapper raises every text token by 1px (micro 12, mini 13, small 14, regular 16) and sets `--px≈0.99`. Treat geometry as app px and text as about 1px larger than the app. |
| **T** | linear.app stylesheets, `:root` and `[data-theme="dark"]` | Design tokens read from CSS: colours, text tiers, speeds, eases, weights, radii, focus ring, scrollbar, menu popup, toast and kbd rules. |
| **R** | https://linear.app/now/how-we-redesigned-the-linear-ui (2024 UI redesign, part II) | Article text plus `redesign2024-*.png` |
| **D** | linear.app/docs (my-issues, filters, custom-views, settings, triage, inbox, display-options) | `docs-*.png`. Real app screenshots, measured from pixels. |
| **C** | linear.app/changelog 2019-12-18 command menu, 2020-08-26 menus | `changelog2019-command-menu.png`, `changelog2020-menus.jpg`. This is the old UI and is used only for pattern grammar. |

**How the docs screenshots were scaled.** The docs PNGs have no known scale, so I derived it two independent ways:
- From the Inter cap height (0.727 em) at 13px. In `docs-my-issues.png` the caps are 20.5px, which gives a scale of 2.17×.
- From the selected sidebar band, 62px, against the 28px sidebar item measured in **H**. This gives 2.2×.

The two agree, so the derived values carry a ±1px error.

## 1. Surface layering (dark)

- The window or frame is `#090a0b`. The content lives on an **inset card** `#0f1011` with radius 12px and a border of `1px rgba(255,255,255,.08)`. The card sits 8px from the window's top, right and bottom edges, and the sidebar sits directly on the frame with no fill and no border. [H: `.YX15kq_frame` bg rgb(9,10,11); `.bur6nq_panel` bg rgb(15,16,17), radius 12, border white 8%, at 325,8 in the frame]
- Background levels are `#08090a`, `#0f1011`, `#141516` and `#191a1b`. Each level adds about 5 RGB. [T: `--color-bg-level-0..3`]
- Raised surfaces are `#1c1c1f`, `#232326` and `#28282c`. The translucent fill is white 5% (`#ffffff0d`). [T: `--color-bg-secondary/tertiary/quaternary`, `--color-bg-translucent`]
- Borders:
  - Opaque borders are `#23252a`, `#34343a` and `#3e3e44`.
  - Translucent borders are white 5% (`#ffffff0d`) and white 8% (`#ffffff14`).
  - Lines are `#37393a` (primary), `#202122` (secondary) and `#18191a` (tertiary).

  [T: `--color-border-*`, `--color-line-*`]
- In a list, the group-header band is `#17181a` on a `#0f1011` list, about 8 RGB lighter. [D: `docs-filters-active.png`, pixel rows 305–394 = (23,24,26) against rows = (15,16,17)]
- Row separators are 1px `#191c21`, which is about white 4% on the card. The header and filter bar use a 1px `#26282e` rule, about white 9%. [D: `docs-filters-active.png`, y=505 (25,28,33) and y=106/205 (38,40,46)]
- There is no separator between a group header and its first row. [D: `docs-filters-active.png`, y=394→395 changes band with no line]
- Dark shadows:
  - low: `0 2px 4px #0000001a`
  - medium: `0 4px 24px #0003`
  - high: `0 7px 32px #00000059`
  - window: `0 12px 64px #08090a`

  [T: `--shadow-low/medium/high`; H: `.Y9zr0W_frame` box-shadow]
- Raised buttons get their edge from a ring, not from a fill: `0 0 0 .5px white 13.7%` plus `0 .5px 1px 1px black 30%`. On hover the ring rises to white 22.9%. [H: `.jRYvIq_button` box-shadow and `:hover`]
- Principle: elevation is expressed in black and white opacities. Themes are generated in LCH from three inputs (base, accent, contrast), and chroma is limited so the UI stays "neutral and timeless". [R: "Appearance" section]
- Hue: Linear's neutrals sit at LCH hue 272 with chroma ≈1, a cool grey. [H: `lch(18.634 1.075 272)`]

## 2. Type

- Faces: Inter Variable for body text and Inter Display for headings. [T: `--font-regular`; R: "We started using Inter Display to add more expression to our headings"]
- Weights: 400, 510 (medium), 590 (semibold) and 680 (bold). These are variable-axis values, not 500/600. [T: `--font-weight-*`]
- App size tokens: micro 11px, mini 12px, small 13px, regular 15px, large 18px, title3 20px, title2 24px, title1 36px. Line heights are 1.4 for micro, 1.5 for mini and small, and 1.6 for regular. [T: `--font-size-*`, `--text-*-line-height`]
- Text has exactly four tiers:
  - primary `#f7f8f8`
  - secondary `#d0d6e0`
  - tertiary `#8a8f98`
  - quaternary `#62666d`

  On `#0f1011` their contrast is 17.9, 13.0, 5.9 and 3.3. [T: `--color-text-*`; contrast computed]
- Observed usage (from **H**, so 1px larger than the app):
  - Sidebar labels are mini, weight 400, tertiary. An active label turns primary. [H: `.kMOFyy`, `.jVPUPY`]
  - Sidebar section labels are micro, weight 400, tertiary. [H: `.dcPANf`]
  - Workspace or view titles are 13px, weight 510, secondary. [H: `.hTpqCJ`]
  - Two-line row: the title is 13px weight 510 secondary, and the subtitle is 12px weight 400 tertiary. [H: inbox `cnWwON`, `gkdkJO`]
  - Toolbar pills and buttons are 12px, weight 510. [H: `.jRYvIq_button`]
  - The page title is 24px, weight 590. [H: `bur6nq_projectTitle`]
  - Property-section headers are 13px tertiary. [H: `e9hK6W_propertySectionHeader`]
- Tracking: −0.13px on 13px text, about −0.01em. [H: computed letter-spacing]
- IDs and counts sit in tertiary next to primary text. Colour is never used for a count. [D: `docs-my-issues.png`, "ENG-416" and "In Review 1"]

## 3. List rows

- A one-line issue row is **≈44px** tall and a group header is **≈36px**. [D: `docs-my-issues.png` bands 96px and 79px at 2.17×; `docs-filters-active.png` 110px and 90px at 2.43× gives 45 and 37]
- Row anatomy, left to right: priority glyph, then the ID in tertiary, then a 14px status glyph, then the title in primary. Right-aligned property chips come last. [D: `docs-filters-active.png`]
- Group header anatomy: status glyph, then the name in primary, then the count in tertiary, all on the tinted band. Groups can be collapsed. [D: `docs-filters-active.png`, `redesign2024-themes.png` "Backlog 21"]
- Two-line row (inbox):
  - The row is 56px tall with `padding 0 8px` and `gap 12px`. Its corners have an 8px radius, and it is inset in the list by `padding 6px 8px 8px`.
  - The avatar is a 32px circle. The text block uses `padding 11px 0` and `gap 2px`.
  - The right column holds a 14px status glyph on top and a 12px tertiary relative time ("5m", "1d") below it.

  [H: `.HfbL1W_row` 261×56 r8; `.h-NbbW_list` padding; `.h-NbbW_rowAvatarPhoto` 32px; `.h-NbbW_rowStatus` 14px]
- Single-line rows in the same component are 40px tall. [H: CSS `.HfbL1W_row{height:calc(40*var(--px))}`]
- Row hover is `rgb(25,26,27)` on the `#0f1011` card. The current or open row is a fainter `rgb(17,18,18)`. [H: `.HfbL1W_row:is(button):hover`; measured row 1 bg]

## 4. Icons

- Icons are drawn on a 16×16 viewBox and rendered at **14px** in the sidebar, buttons and toolbar. Some list and team rows render them at 16px, and chevrons at 12px. [H: svg inventory, `14x14 vb=0 0 16 16`]
- The style is solid or filled-outline glyphs that take `fill` from the text tier, not 1.5px hairline strokes. [H: svg `fill` equals the text colour of the parent tier; R: sidebar images]
- An icon's colour follows its label tier: tertiary at rest, primary on hover or active, through `--icon-replacement-color`. [T: `.LA1Eta_itemButton:hover{--icon-replacement-color: var(--color-text-primary)}`]
- The gap between icon and label is 6px in sidebar items and buttons, and 4px in compact item buttons. [H: `.LA1Eta_item gap 6`, `.LA1Eta_itemButton gap 4`]

## 5. Status and priority glyph language

- Status is one 14px circle family that encodes progress by how much of the circle is filled. A ≈2px ring sits around a pie, with a gap between ring and pie. [D: `docs-filters-glyphs-crop.png`; ring outer diameter 35px at 2.43× = 14.4px, ring 5.3px ≈ 2px]
  - **Backlog** is a dashed ring in grey. [D: `docs-my-issues.png`]
  - **Todo** is a solid ring in light neutral `#e2e2e2`. It is not grey. [D: `docs-filters-active.png` pixel 226]
  - **In Progress** is a ring with a half pie in yellow `#f0bf00`. [D and H: rgb(240,191,0)]
  - **In Review** is a ring with a three-quarter pie in green `#26a644`. [D and H: rgb(39,166,68)]
  - **Done** is a filled disc with a check in the brand indigo `#5e6ad2`. [D: `redesign2024-inbox-dark.png`]
  - **Triage** is a filled disc with a two-way arrow in orange `#fc7840`. [H: `home-hero-inbox-triage.png`, rgb(252,120,64)]
- Priority:
  - Three ascending bars, where the filled bars show the level and the rest stay dim. [D: `docs-my-issues.png`]
  - "No priority" is three dots in tertiary. [D: `docs-filters-active.png`; H: "Set priority"]
  - [unverified] Urgent is a filled red square with "!". It does not appear in the captured screenshots.
- Unread is a small dot in the accent colour placed before the title. [D: `docs-inbox.png`; H: `.h-NbbW_unreadDot` rgb(94,106,210)]
- Rule: colour lives only in the glyph. Status names, row text and row backgrounds stay neutral. [D: every list screenshot]

## 6. Selection, hover and focus

- **Hover appears instantly and fades out over 150ms.** The rule is `--speed-highlightFadeIn: 0s` and `--speed-highlightFadeOut: .15s`. The base element carries `transition: background-color .15s var(--ease-out-quad)`, and `:hover` sets `transition-duration: 0s`. [T: `:root` speeds; H: `.HfbL1W_row:hover`, `.LA1Eta_itemButton:hover`, `.jRYvIq_button:hover{transition:none}`]
- Hover is gated behind `@media (any-hover: hover)`. [T: rules duplicated inside that media query]
- In the sidebar, hover is white 2.5% (bg-translucent mixed 50%) and the current item is white 5%. The label and icon turn primary. [T: `.LA1Eta_itemButton:hover`; H: active `LA1Eta_item` bg white 5%]
- Menu items:
  - Highlight is white 8% and pressed is white 13%.
  - The highlight is a **pill inset 5px** from the menu edge, with an 8px radius.
  - A disabled item is shown at opacity 0.5.

  [T: `._0AH76q_item::before{inset:0 5px;border-radius:8px}`, `--menu-highlight #ffffff14`, `--menu-pressed #ffffff21`]
- Selection in the palette and in lists is an inset tinted pill. The 2019 command menu used a 3px left accent bar, which the current UI dropped. The 2024 redesign also removed the selected-row edge bar seen in the earlier UI. [C: `changelog2019-command-menu.png`; D: `docs-inbox-snooze-palette.png`; R: `redesign2024-before-invertedL.png` against `redesign2024-inbox-dark.png`]
- Focus ring: `2px solid`, offset 2px. Rows and full-width items use an inset ring with offset equal to minus the ring width. Mouse focus is hidden with `:focus:not(:focus-visible){outline:none}`. [T: `--focus-ring-*`, `.Fzcv4W_focusRingInset`, global `:focus-visible`]
- Multi-select uses Shift+X or Shift-click. The 2020 list showed a checkbox column. [D: board-layout docs; C: `changelog2020-menus.jpg`]

## 7. Sidebar

- The sidebar is 240px wide. The marketing variable says 232. [H: `.LA1Eta_sidebarColumn` 240; wrapper `--sidebar-width:232px`]
- An item is 28px tall with `padding 0 8px`, `gap 6px` and a 6px radius. [H: CSS `.LA1Eta_item{height:calc(28*var(--px))}`]
- The header row is 28px with `padding 0 12px 0 20px` and shows the workspace or title at 13px weight 510 in secondary. [H: `.LA1Eta_sidebarHeader`]
- Sections are 20px apart. Each section label is micro, tertiary, and followed by a ▾ caret that collapses the section. [H: `.bur6nq_items gap 20px`; R: `redesign2024-sidebar-align-dark.png`]
- Personal items (Inbox, My issues) sit at the top with no heading and are "visually distinct from workspace items". Counts are right-aligned in a small rounded square with a tinted background. [R: `redesign2024-sidebar-align-dark.png`, `redesign2024-themes.png` "3"]
- Alignment rule: icons share one column and labels share another. Section labels start on the icon column. Nested team items indent by exactly one icon column. [R: red guide lines in `redesign2024-sidebar-align-*.png`]
- The sidebar plus the top header form one "inverted L" of chrome that controls the content view. [R: "Concept exploration"; `redesign2024-before-invertedL.png`]

## 8. Header and toolbar density

- The view header bar is 48px with `padding 0 12px 0 19px`. It holds a breadcrumb at 13px in secondary with chevron separators, and right-side 28px actions spaced 4–6px apart. [H: `.CU6rKG_artifactBar` 47.5px; `_3iNVRG_barControls gap 4`]
- View tabs are separate 28px pills with no container box, 12px weight 510, full radius and 6px gaps. [H: `.bur6nq_pills gap 6`, `.jRYvIq_button`]
  - The active pill uses `lch(18.6 1.1 272)` ≈ `#2a2b2d` with white text.
  - An inactive pill is transparent with `lch(61.8 1.2 272)` ≈ `#94969a` text.
- The filter or display row is ≈40px, separated by a 1px rule. [D: `docs-filters-active.png` 98px at 2.43×]
- The display-options popover has a segmented List/Board control at the top. Its rows put the label on the left and the control on the right, and its groups are split by full-width rules. [D: `docs-display-options.png`, `docs-inbox-display-popover.png`]
- Settings layout:
  - Rows sit in bordered groups with 8–10px corners.
  - Each row has a 13px title and a 12–13px tertiary description on the left, and its control on the right.
  - Separators are **inset**: they start at the text's left edge rather than running edge to edge.

  [D: `docs-settings.png`]
- The 2024 redesign had two layout goals: "reduce visual noise, maintain visual alignment, and increase the hierarchy and density of navigation elements", and making the chrome removable so it works in a browser as well as natively. [R: intro and "Environment"]

## 9. Command menu (Ctrl/Cmd K)

- Structure, top to bottom [D: `docs-inbox-snooze-palette.png`; C: `changelog2019-command-menu.png`]:
  1. A context chip such as "ENG-123 – Rewrite Reminder Docs", in 12–13px on a white 6% tint with a 4–6px radius.
  2. A large input of ≈18px with a tertiary placeholder ("Type a command or search…").
  3. A 1px divider.
  4. Result rows.
- The panel is `#1b1d20` with a 12–14px radius. Rows have a ≈46px pitch and a 16px icon, label and right-aligned meta (a value or shortcut). The highlight is an inset pill `#2e3137` with an ≈8px radius. [D: `docs-inbox-snooze-palette.png` bands (27,29,32) and (46,49,55); pitch 92px at ≈2×]
- Shortcut hints are kbd squares: 20×20, 5px radius, 0.8em, weight 510. [T: `.S36ykG_variant > kbd`; C: "A", "I", "S", "⇧ E"]
- The context menu (right-click) has 32px items:
  - Each item has an icon, a label, a shortcut and a ▸ submenu caret.
  - Separators divide the action groups.
  - Text is 12px at weight 450, and icons are `#a4a5aa`.

  [T: `._0AH76q_item`; C: `changelog2020-menus.jpg`]
- The popup surface:
  - It uses `--color-bg-secondary` at 80% with `backdrop-filter: blur(20px)`.
  - Border is white 8%, radius 14px, `padding 5px 0`, and shadow `0 8px 32px #08090a`.
  - Minimum width is max(anchor, 175px).

  [T: `._0AH76q_popup`]

## 10. Alert, triage and empty states

- **Triage** is the "needs a decision" pattern. Items land in a dedicated queue. The open item shows explicit **Accept** and **Decline** pill buttons (28px, icon plus label) in the header, with keys 1, 2, 3 and H for accept, decline, duplicate and snooze. [H: `home-hero-inbox-triage.png`, `_3iNVRG_triageControls`; D: triage docs text]
- The triage list is two-line: the title, then the source with its icon or avatar, plus the ID and age on the right in tertiary. [D: `docs-triage.png`]
- Toasts:
  - Size 364px wide, with `padding 16px 24px 16px 16px` and a 6px radius.
  - Border `--color-border-primary`, background `--color-bg-primary` and shadow `--shadow-medium`.
  - Placed bottom-right with a 16px offset.

  [T: `.TBAOqq_toast`, `.TBAOqq_toastWrapper`]
- [unverified] No empty-state screenshot was captured, so none of the empty-state values here are measured.

## 11. Motion

- Speeds:
  - Hover-in is 0s and hover-out 150ms.
  - Quick is 100ms and is used for colour changes on links and text.
  - Regular is 250ms.
  - Button background, colour and ring transitions are 150ms.

  [T: `--speed-*`; H: `.jRYvIq_button` transition]
- Popups take 80ms to enter (opacity plus translate) from 4px toward the side of their trigger, and 60ms to exit. [T: `._0AH76q_popup` transition and `--enter-x/y`]
- Eases:
  - ease-out-quad `cubic-bezier(.25,.46,.45,.94)` for highlights and colour.
  - ease-out-cubic `(.215,.61,.355,1)` for fades.
  - ease-out-quint `(.23,1,.32,1)` is available.
  - Nothing bounces.

  [T: `--ease-*`; H: transitions]
- The scrollbar is a 6px thumb on a white 10% track and grows to 10px while active. Hover is white 20%, active white 40%, and the gap 4px. [T: `--scrollbar-*`]

## 12. What NOT to take

- Linear's brand indigo or purple (`#5e6ad2`, `#7170ff`, `#828fff`). It covers the accent, the Done glyph colour, the toggle "on" colour, the unread dot and the selection mix. RAM keeps **clay `#d97757`** as its only accent. [T: `--color-accent`; D: `docs-settings.png` toggles]
- The logo (striped disc), the name "Linear", their wording ("Triage", "Inbox", "My issues" as labels), and their custom icon set and SVG paths. Draw our own glyphs; reuse the idea, never the paths.
- Illustrations and marketing décor: the hero shine and grain, gradient backdrops behind screenshots, the light-sweep frames, and the 20px marketing frame radius.
- The cool hue 272. RAM stays in **one warm grey family**, per the anti-slop law "one grey family" and the owner's Canon.
- Inter and Inter Display. On Windows the native analogue of Linear's "rely on Apple standards" is Segoe UI Variable, which Canon already uses. [R: "I often relied on Apple standards"]
- The 2019 left accent bar on the highlighted row. Linear dropped it, and the craft floor bans side bars.
- AI and agent chrome (Agent, Autopilot, composer), the left icon rail, and the tab strip.
- 44px rows as-is. Linear titles are prose; RAM rows are dense numbers for more than 100 accounts (PRODUCT.md "Dense lists").

## 13. Map to RAM Next (Canon v2)

Canon values are quoted from `canon.html`. "Check" says how to verify each item in the built mock.

### Surfaces
- **Frame plus inset card.** The sidebar and frame use `#151413`. Main, aux and table sit on one inset card `#1b1a19` (Canon `--ground`) with a 12px radius and `1px rgba(255,255,255,.07)` border, inset 8px from the window's top, right and bottom. This replaces Canon's flat grid with full-height `border-left/right` rules. Check: computed styles of `.main` and `.aux` wrappers. [from §1 H]
- **Warm level ramp.** Use `#151413` (frame) → `#1b1a19` (card) → `#211f1e` (group band and pill active) → `#242321` (row hover) → `#2a2826` (popover). Each step is about +5 RGB, which replaces Canon's `--panel`, `--raised` and `--hover` mix. Check: no other background hex in the CSS. [§1 T levels]
- **Separators.** Rows use `1px rgba(255,255,255,.04)`. The header and toolbar rule is `rgba(255,255,255,.08)`. There is no rule under group headers. Check: the `border-bottom` of `tr.g` is none. [§1 D]
- **Raised controls.** Secondary buttons get a ring of `0 0 0 .5px rgba(255,255,255,.14)` plus `0 .5px 1px 1px rgba(0,0,0,.3)` instead of a 1px solid border. Hover raises the ring to .23. [§1 H]

### Type
- Keep Segoe UI Variable, 13px base. Use the variable weights 400, 510 and 590, which Segoe's wght axis supports. Check: no `font-weight:500/600` literals remain.
- Use four text tiers in place of Canon's three:

  | Tier | Hex | Contrast on `#1b1a19` | On `#242321` hover | Use |
  |---|---|---|---|---|
  | Primary | `#edebe9` | 14.6 | | |
  | Secondary | `#cdc8c3` | 10.5 | | |
  | Tertiary | `#948e88` | 5.4 | 4.85 | |
  | Quaternary | `#6b6661` | 3.1 | | Glyphs and disabled only, never body text |

  Check: contrast is ≥4.5 for every text tier used on body text. [§2 T]
- Account names are 13px at weight 510 in primary. Alias, group, game and last-used are 13px weight 400 in secondary or tertiary. Numbers are tabular. Group header labels are 12px at weight 510 with the count in tertiary. The page title is 20px at weight 590 with −0.01em tracking. [§2 H]

### Account rows
- Rows are **36px** and group headers **32px** on the `#211f1e` band. This keeps Linear's 44:36 rhythm but stays denser than Canon's 39px, for more than 100 accounts. Padding stays 0 8px, with 20px at the table's outer edges. Check: computed `tbody td` height is 36. [§3 D; PRODUCT.md "Dense lists"]
- Row anatomy, mirroring Linear's ID-glyph-title order:
  1. Checkbox
  2. Avatar, 20px
  3. Name
  4. Alias in tertiary
  5. Group, shown only when the list is not grouped by group
  6. State glyph and label
  7. Game
  8. CPU and RAM
  9. Last used

  [§3 D]
- Hover is `#242321`, instant in and 150ms out with ease-out-quad. Check: `tr.row` has `transition: background-color .15s cubic-bezier(.25,.46,.45,.94)` and `:hover` sets `transition-duration:0s`. [§6 T]
- **Drop the whole-row red tint** on Cookie expired (`tr.dead td{background:var(--crit-tint)}`). Colour lives only in the glyph, and the row offers an inline "Đăng nhập" fix button. [§5 rule]

### State glyphs (replace Canon's 7px dots)
All glyphs are 14px, drawn by us in SVG: a 1.75px ring, a 1.5px gap, and a pie or disc inside. Colours come from Canon's existing semantic set. Labels stay secondary text, not coloured. Check: `.st` label colour is secondary for every state.

| State | Vietnamese | Glyph | Colour | Parallel in Linear |
|---|---|---|---|---|
| **In game** | Đang chơi | Ring plus full disc | `--ok #86b98a` | Done, minus the brand colour |
| **Idle** | Rảnh | Solid ring, empty | `#948e88` | Todo |
| **Launching** | Đang mở | Ring plus half pie | `--info #8fb1d9` | In Progress |
| **Cookie expired** | Cookie hết hạn | Filled disc with an "!" knocked out | `--crit #ee6d62` | Triage or Urgent |

- In game uses no ring gap.
- While Launching, the pie may rotate at 1 turn per 1.2s linear. With `prefers-reduced-motion` it stays static.
- Cookie expired is the only state that also carries the inline fix action.

[§5 D/H]

### Selection, hover and focus
- Selected rows use a clay tint at 10% (Canon `--clay-tint` .11, kept) and a clay checkbox fill. Check: one accent hue.
- The focused row gets an **inset** 1px clay ring at 42% (`outline:1px solid var(--clay-line); outline-offset:-1px` on the `tr`). This replaces Canon's three per-cell `box-shadow` rules. Check: a single outline rule. [§6 T inset ring]
- The global `:focus-visible` style is `2px solid var(--clay)` with offset 2px, plus `:focus:not(:focus-visible){outline:none}`. [§6 T]
- The sidebar item at rest has no fill. Hover is white 2.5%, and the current item is white 5% with the label in primary. Canon's `--raised` and `--hover` fills are removed from `.nav`. [§6 T/H]

### Sidebar groups
- Width stays 212px, Canon's value. It was not changed to Linear's 240 because RAM has fewer sections. Items are 28px (Canon `.nav` 32 and `.grp` 30 both become 28) with `padding 0 8px`, `gap 8px` and a 6px radius. [§7 H]
- Nav items have no heading. Then come 20px of space, the "Nhóm ▾" section label (12px tertiary, collapsible), and the groups. Check: a 20px gap between sections.
- The group swatch is an 8px square centred in a **14px icon slot**, so group labels line up on the same column as the nav labels. Counts are right-aligned, 12px tertiary and tabular. Check: the left x of the labels is the same for `.nav` and `.grp`. [§7 R alignment rule]
- When an account is dragged over a group, that group item shows white 5% fill plus a 1px clay ring at 42%. [unverified: Linear's drag style was not captured]
- "+ Nhóm mới" appears as a 28px ghost item that is visible only on hover of the section label. [§7 R]

### Header and toolbar
- The top bar is 48px instead of 52. Search becomes a 28px "Tìm hoặc chạy lệnh… Ctrl K" trigger that opens the palette, rather than a 420px inline field. Check: `.top` height is 48. [§8 H]
- State tabs ("Tất cả 14", "Đang chơi 11"…) become separate 28px pills at 12px weight 510 with full radius and 6px gaps, and no surrounding box (Canon's `.tabs` container is removed). The active pill is `#211f1e` in primary; inactive pills are transparent in tertiary; counts are in tertiary. [§8 H]
- The selection bar ("3 đã chọn · Đóng client · Chuyển nhóm · ✕") is made of 28px pills. Only the count is clay. [§8 H]
- The "Thêm tài khoản" primary stays the light button but at 28px height.

### Join panel (aux)
- It follows Linear's properties column: section header 13px tertiary, sections 24px apart, and column padding 16px. [§8, H `_3iNVRG_properties gap 30`]
- PlaceId, JobId and VIP fields are 30px inputs on the card with ring borders. The resolved game name is a tertiary suffix chip.
- "Xáo server" is a settings-style row: title and tertiary description on the left, switch on the right. [§8 D settings]
- The **Vào game** button is 32px with an 8px radius and clay fill. The coloured glow shadow (`0 4px 14px -6px clay`) is removed in favour of the ring and a 1px top highlight. It shows a `Ctrl J` kbd hint. [§1 H ring; §9 T kbd]
- The details section uses label-left and value-right `dl` rows of 28px; Canon's 8px row gap becomes a 28px row height. The JobId stays in monospace because it is data. Action buttons are 28px pills. [§8 H property rows]

### Command palette (Ctrl K)
- 640px wide, near the top of the window.
- A context chip such as "3 tài khoản đã chọn" or "FarmBF_01".
- A 16px input with the placeholder "Gõ lệnh hoặc tìm…" and a 1px divider.
- 36px rows: a 14px icon, the label, and a right-aligned kbd (20×20, 5px radius).
- The highlight is an inset pill of white 6% with an 8px radius and **no side bar**.
- Groups: Tài khoản, Vào game, Nhóm, Cài đặt.
- It enters in 80ms (opacity plus translateY −4px) and exits in 60ms, both ease-out-quad.

Check: no `border-left` anywhere in the palette. [§9]

### Right-click account menu
- Items are 30px: a 14px icon, the label, a shortcut hint, and a ▸ caret for "Chuyển nhóm".
- Separators split the groups: Vào game / Đóng client, Sao chép cookie / Mở trình duyệt, and Xoá.
- The highlight is an inset 4px pill with a 6px radius. The surface uses `#2a2826` with `blur(20px)` and white 8% border, a 10px radius and shadow `0 8px 32px rgba(0,0,0,.5)`.

[§9 T/C]

### Needs attention, alerts and toasts
- The "Cần xử lý 2" tab acts as RAM's triage queue. With a dead-cookie account focused, the aux panel header shows **Đăng nhập lại** and **Bỏ qua** pills with keys 1 and 2. [§10 H]
- The header alert "1 cookie hết hạn" stays as one line: a crit glyph, then tertiary text, then a 28px pill.
- Toasts (launch results, bulk errors) are 360px wide, bottom-right with a 16px offset, a 6px radius and the card background. They have a white 8% ring, `--shadow-medium`, and `padding 14px 20px 14px 14px`. [§10 T]
- The empty group or filter state, which is RAM's own design because none was evidenced, is a centred quaternary 14px glyph with one 13px secondary line that says how to fill it ("Kéo tài khoản vào đây hoặc nhấn + Thêm tài khoản"), plus one 28px pill. [anti-slop law 8]

### Motion tokens
| Token | Value | Use |
|---|---|---|
| `--t-hover-in` | 0s | |
| `--t-hover-out` | 150ms | |
| `--t-quick` | 100ms | Colour changes |
| `--t-regular` | 250ms | Panel and aux reveal |
| `--t-menu-in` | 80ms | |
| `--t-menu-out` | 60ms | |
| `--ease-out-quad` | `cubic-bezier(.25,.46,.45,.94)` | Highlights and colour |
| `--ease-out-quint` | `cubic-bezier(.23,1,.32,1)` | Spatial moves |

Rows never animate in, and `prefers-reduced-motion` drops the translate. [§11 T]

### Browser surfaces
- Scrollbar: a 6px thumb at white 10% that becomes white 20% on hover, with a 4px gap and a transparent track. This replaces Canon's 10px thumb. [§11 T]
- Text selection and the caret stay clay, as in Canon.

## Open gaps

- Linear empty states and the urgent priority glyph were not captured, so §10 and §13 use RAM-authored values for them, marked [unverified].
- The exact app row height comes from docs screenshots scaled by cap height. It is accurate to ±1px; 44 and 36 are the best estimates.
- The command-menu metrics come from the snooze palette (2025 docs) and the 2019 changelog. The current Ctrl K palette itself was not captured.
