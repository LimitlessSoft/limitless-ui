# Design system

Best first. Items 1 and 2 matter most: every widget, old and new, builds on them.

1. **Color tokens by role.** `Theme` (`src/ui/theme.rs`) has about 15 colors named after widgets
   (`button_hover`, `switch_on`, ...). Instead:
   - color scales with shades from 50 to 950: `brand`, a gray scale, and red/yellow/green for status;
   - groups named by role on top of the scales: `text-*`, `fg-*`, `bg-*`, `border-*`, `focus-ring`.

   What this gives us:
   - `Theme::with_brand(color)` builds the whole brand scale, so changing the brand color is one call.
   - Dark mode is the same role names with different values.
   - `Alert`, `Badge` and `Toast` read success/warning/error colors from the theme.
2. **Paired colors.** Every background color has a matching text color (`primary` / `primary_text`,
   `muted` / `muted_text`), so contrast stays right when the theme changes.
3. **Focus ring as a theme value.** Today only `Accordion` draws one. Every focusable widget should draw the same ring.
4. **Shadow and radius scales** (`xs` to `2xl`) instead of one `radius` and shadows set per widget.
5. **A shared `size` (sm/md/lg) on every input**, so `Button`, `TextBox`, `ComboBox` and others line up in height.
