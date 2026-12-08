# Ideas from Fragments

Source: https://www.usefragments.com/ (looked at 2026-12-08).

Fragments is a React tool for coding agents. It checks agent-written UI against the project's design tokens,
flags hard-coded colors and spacing, draws a few layout options to pick from, and takes screenshots at set widths.
The same check runs in the agent, in a desktop app and in CI.
Its license is "Fragments Local Use License", so we take ideas only. Don't copy its code.

## Ideas

Best first.

1. **Screenshots at several sizes.** Fragments screenshots the page at set widths so an agent can look at it.
   For us: render a demo offscreen to PNG at a few window sizes (e.g. 800, 1280, 1920 wide) and compare
   against stored images in CI. This is the screenshot-test plan we already agreed on.
2. **A baseline file for gradual strictness.** Fragments puts existing problems in `.fragments/baseline.json`
   and fails CI only on new ones. Same idea for screenshot diffs and for any lint below.
3. **Theme drift lint.** A small tool in `tools/` that flags raw colors and pixel values in widget code
   (e.g. `0xFF…`, `radius = 4.0`) that should come from `Theme`. It keeps `set_theme` / `override_theme`
   working for every widget.
4. **Accessibility checks as tests.**
   - Contrast ratio for every `Theme` text/background pair.
   - A minimum 24px click target for every widget.

   Both are easy to compute, since we do our own layout and drawing.
5. **Same check locally and in CI.** One `cargo xtask check` that the self-hosted CI runs unchanged,
   so local and CI results always match.
6. **A widget catalogue for agents.** A machine-readable list of widgets, their builder methods and `Theme` fields,
   so agents use the library correctly instead of guessing. The README is already most of the way there.
7. **Variant pages.** A demo mode that shows 2–3 layouts or themes side by side. Nice to have, lower value.

## Not for us

Fragments' offline-first approach, desktop app and hosted review links are built around web apps.

## Suggested order

1 and 2 together (they finish the screenshot tests), then 4 (cheap, catches real bugs).
