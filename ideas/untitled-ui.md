# Ideas from Untitled UI React

Source: https://www.untitledui.com/react (looked at 2026-12-08).

Untitled UI React is React, Tailwind and React Aria, so none of its code fits this project. We take ideas only.
Some of its components are MIT-licensed; the paid PRO ones are not. Don't copy their code or exact visuals.

## Design system

Best first. Items 1 and 2 matter most: every widget, old and new, builds on them.

1. **Color tokens by role.** `Theme` (`src/ui/theme.rs`) has about 15 colors named after widgets
   (`button_hover`, `switch_on`, ...). Untitled UI has:
   - color scales with shades from 50 to 950: `brand`, a gray scale, and red/yellow/green for status;
   - groups named by role on top of the scales: `text-*`, `fg-*`, `bg-*`, `border-*`, `focus-ring`.

   What this gives us:
   - `Theme::with_brand(color)` builds the whole brand scale, so changing the brand color is one call.
   - Dark mode is the same role names with different values.
   - `Alert`, `Badge` and `Toast` read success/warning/error colors from the theme.
2. **Focus ring as a theme value.** Today only `Accordion` draws one. Every focusable widget should draw the same ring.
3. **Shadow and radius scales** (`xs` to `2xl`) instead of one `radius` and shadows set per widget.
4. **A shared `size` (sm/md/lg) on every input**, so `Button`, `TextBox`, `ComboBox` and others line up in height.

## Missing widgets

Easy:
- `Pagination`
- `Steps`: a progress stepper
- `TagInput` / `MultiSelect`: chips inside a field
- `CodeInput`: separate boxes for a one-time code
- `AvatarGroup`: overlapping avatars with "+N"
- Featured icon: an icon in a tinted circle, for empty states and dialogs

Medium:
- `CommandPalette`: Ctrl+K, fuzzy search
- `ActivityFeed` / `Timeline`
- `FilterBar`
- `Carousel`
- `FileDrop`: needs winit's file drag-and-drop events

Bigger:
- `Sidebar` navigation with collapsible groups and badges (`PowerWindow` covers part of this)
- Rich text editor
- `QrCode`

## Page examples

Untitled UI ships whole pages: dashboard, settings, login, 404. Building a few as demos in `demos/` would show
layout gaps faster than single-widget samples. They also make good first targets for the planned screenshot tests.
