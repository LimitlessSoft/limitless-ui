# Ideas from shadcn/ui

Source: https://ui.shadcn.com/ (looked at 2026-12-08).

shadcn/ui is React and Tailwind, so none of its code fits this project. We take ideas only.

We already have most of its list: accordion, alert, avatar, badge, breadcrumb, button group, calendar, card, chart,
code block, combobox, date picker, dialog, drawer/sheet, empty state, kbd, menu/menubar, popover, progress, radio,
resizable (`Splitter`), scroll area, skeleton, slider, spinner (`Loader`), switch, table, tabs, textarea, toast, tooltip.

Some items here are also in [untitled-ui.md](untitled-ui.md) (`CommandPalette`, `Pagination`, `CodeInput`,
`Carousel`, page examples). Both sites having them is a sign they're worth building.

## Missing widgets

Best first.

1. **`CommandPalette`**: Ctrl+K, a search box over actions, grouped, with shortcut hints.
   Builds on `AutoComplete`, `Kbd` and `Dialog`.
2. **`InputGroup`**: a text box with a prefix or suffix: an icon, `https://`, a button or a unit.
3. **`Field`**: a wrapper with label, description and error text, so every form looks the same.
4. **`CodeInput`** (shadcn: Input OTP): N single-character boxes that move focus on their own and accept a pasted code.
5. **`Pagination`**: pairs with `Table`.
6. **`HoverCard`**: a popover that opens on hover. `Tooltip` with any widget inside.
7. **`Item`**: a list row with picture, title, description and actions on the right. For `ListView` and settings pages.
8. **`Carousel`** and **`Toggle`** (a single on/off button). Low priority.

## Chat widgets

shadcn's newest section ("AI Elements"). Cheap for us since `CodeBlock` and `TreeView` exist:
- message bubbles
- a chat scroller that stays pinned to the bottom while new messages arrive
- a collapsible "reasoning" block
- terminal output

## Beyond widgets

- **Blocks**: ready-made screens (login, dashboard with sidebar + charts + table, settings). For us: example apps in
  `demos/` that show widgets used together, not one at a time.
- **Paired colors**: every background color has a matching text color (`primary` / `primary-foreground`,
  `muted` / `muted-foreground`), so contrast stays right when the theme changes. Fits the role-based tokens in
  [untitled-ui.md](untitled-ui.md).
- **Preview and code side by side**: each demo page gets a "Code" tab built from our own `CodeBlock`.
- **`llms.txt`**: one flat API summary file so AI tools can write code against the library.
