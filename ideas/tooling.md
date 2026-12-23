# Testing, tooling and demos

Best first.

1. **Screenshots at several sizes.** Render a demo offscreen to PNG at a few window sizes (e.g. 800, 1280,
   1920 wide) and compare against stored images in CI. This is the screenshot-test plan we already agreed on.
2. **A baseline file for gradual strictness.** Record existing problems in a baseline file and fail CI only
   on new ones. Same idea for screenshot diffs and for any lint below.
3. **Accessibility checks as tests.**
   - Contrast ratio for every `Theme` text/background pair.
   - A minimum 24px click target for every widget.

   Both are easy to compute, since we do our own layout and drawing.
4. **Theme drift lint.** A small tool in `tools/` that flags raw colors and pixel values in widget code
   (e.g. `0xFF…`, `radius = 4.0`) that should come from `Theme`. It keeps `set_theme` / `override_theme`
   working for every widget.
5. **Same check locally and in CI.** One `cargo xtask check` that the self-hosted CI runs unchanged,
   so local and CI results always match.
6. **A widget catalogue for agents.** A machine-readable list of widgets, their builder methods and `Theme` fields
   (an `llms.txt`-style flat API summary), so AI tools use the library correctly instead of guessing.
   The README is already most of the way there.
7. **Page examples.** Whole screens in `demos/` (login, dashboard with sidebar + charts + table, settings, 404)
   that show widgets used together. They show layout gaps faster than single-widget samples and make good
   first targets for the screenshot tests.
8. **Preview and code side by side.** Each demo page gets a "Code" tab built from our own `CodeBlock`.
9. **Variant pages.** A demo mode that shows 2–3 layouts or themes side by side. Nice to have, lower value.

Suggested order: 1 and 2 together (they finish the screenshot tests), then 3 (cheap, catches real bugs).
