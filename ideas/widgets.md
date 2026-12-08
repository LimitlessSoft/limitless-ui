# Missing widgets

Best first.

1. **`CommandPalette`**: Ctrl+K, fuzzy search over actions, grouped, with shortcut hints.
   Builds on `AutoComplete`, `Kbd` and `Dialog`.
2. **`InputGroup`**: a text box with a prefix or suffix: an icon, `https://`, a button or a unit.
3. **`Field`**: a wrapper with label, description and error text, so every form looks the same.
4. **`CodeInput`**: N single-character boxes for a one-time code that move focus on their own and accept a pasted code.
5. **`Pagination`**: pairs with `Table`.
6. **`HoverCard`**: a popover that opens on hover. `Tooltip` with any widget inside.
7. **`Item`**: a list row with picture, title, description and actions on the right. For `ListView` and settings pages.

## Smaller

- `Steps`: a progress stepper
- `TagInput` / `MultiSelect`: chips inside a field
- `AvatarGroup`: overlapping avatars with "+N"
- Featured icon: an icon in a tinted circle, for empty states and dialogs
- `Toggle`: a single on/off button

## Medium

- `ActivityFeed` / `Timeline`
- `FilterBar`
- `Carousel`
- `FileDrop`: needs winit's file drag-and-drop events

## Bigger

- `Sidebar` navigation with collapsible groups and badges (`PowerWindow` covers part of this)
- Rich text editor
- `QrCode`

## Chat widgets

Cheap for us since `CodeBlock` and `TreeView` exist:
- message bubbles
- a chat scroller that stays pinned to the bottom while new messages arrive
- a collapsible "reasoning" block
- terminal output
