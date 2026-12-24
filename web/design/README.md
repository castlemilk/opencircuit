# The OpenCircuit design system

OpenCircuit is a tool for drawing real circuits, so its look follows the rules copper follows: black board, bare metal, straight lines and one marked corner. It should feel precise, calm and expensive. It is a relative of Beneb, with its own mark, colours and corner.

## Colour is a signal

- Build every screen from `void`, `ground`, `panel` and `raised`, with `ink`, `ink-2` and `ink-3` for text. If a screen has no circuit on it, it has no colour on it.
- A metal always names a layer: `copper` is the top, `brass` the first inner, `verdigris` the second inner, `cobalt` the bottom. The same four colour scope channels one to four. Never use a metal for a button, a link or a brand moment.
- `fault` means a rule is broken. `caution` means close to a limit. Both always come with an icon and words.
- White is what matters now: the main button, the chosen thing, current that is flowing.
- Printed sheets use the paper theme. Its metals are darker so they read on white.

## The pin 1 corner

Every chip marks its first pin with a cut corner. Ours is one 45 degree cut at the top left. It goes on the main button, the first segment of a group, folder tabs, menus and panels. It never goes on another corner, and nothing else is cut or rounded.

## Type

- Headings are Hubot Sans at its widest, set tight, in sentence case, and they end with a full stop on pages: "Take it apart." In the apps they don't.
- Words in the apps are Hubot Sans at 13px. Nothing is smaller than 11px, and 11px is for units.
- Every figure a person might compare is Martian Mono at 75% width, right aligned, with a fixed number of digits.

## Words

- Say what a person gets, then how. "Leave with everything", then the twelve formats.
- Plain verbs. "Run it before you build it", not "Leverage simulation-driven design".
- A fault names the part, the distance and the fix: "CH1_Q and CH1_RL are 0.4 mm too close. Move either one right."
- Claim only what the code does today. OpenCircuit is an alpha, and pages say so.

## Lines and space

- Draw traces, icons and diagrams at 0, 45 and 90 degrees only.
- Depth has three levels. The `void` is the bench. A plate (`plate-top` to `plate-low`, with a `plate-edge` hairline) lies on it. A `well` is cut into a plate for anything you look into: fields, segments, plots. Buttons are keys (`key-top` to `key-low`) that stand up from the plate, with a hairline of light on the top edge.
- No soft shadows under panels. Light comes from above, and only edges catch it.
- The apps are dense, with 26px rows. Pages are open, with one idea to a section.

## Getting around

- The rail is a trace. It is copper up to where you are and grey after, and it jogs round a via beside the current place.
- Side panels dock, fold away or float. Tabs inside a panel are words. Tabs over the board are folders, because the board belongs to them.
- On a phone the rail moves to the bottom, and panels open as sheets over the board.
- Every page of the site has one menu, `menu.css` and `menu.js`: a solid plate that floats, with the main act at its end. It never lets the page show through.
- Its trace runs from the mark to a via under the page you are on, or under what you are pointing at.
- A panel holds three places, each with a real picture and one line, then a way to the whole page. What is in them is in `web/site/menu.js`. `scripts/menu-pictures.py` cuts the pictures.
- The links work before the script arrives. A page starts its content 84px down, and anything that sticks does so at 96px.

## Pictures

Boards are ray traced or drawn by the engine itself, on black, lit from behind and low. Show real boards from real files. No people, hands or stock workbenches.

## Motion

- `current` runs along a net at one speed, everywhere. It shows that something is live.
- `travel` moves the camera and lifts layers apart. `settle` opens panels. `quick` answers a press.
- With reduced motion on, scenes hold a finished frame and only data moves.

## Using it in code

`web/design/tokens.json` is the one source for colours, washes, sizes, type and motion. Change it there, then run:

```
node scripts/design-tokens.mjs
```

That writes four files, which nobody edits by hand:

- `web/design/tokens.css` for pages and the studio, as `var(--copper)`.
- `web/design/tokens.js` for drawing on a canvas, as `tone("copper", 0.3)`.
- `crates/opencircuit-desktop/src/tokens.rs` for the desktop app, as `COPPER`.
- `crates/opencircuit-desktop/src/icons.rs`, the icons from `web/design/icons.js`.

Everything else builds on those:

- `kit.css`: the controls. `frame.css`: the bar, rail, docks and status line. `fonts.css`: the two typefaces.
- `icons.js`: the icons and the mark. `draw.js`: boards, schematics and scopes drawn as SVG.
- `studio.css` and `studio.js`: the kit laid over the studio. `web/site/site.css`: the kit for pages.
- `menu.css` and `menu.js`: the site's menu.
- `theme.rs` in the desktop app draws the same controls in egui.

`node scripts/design-tokens.mjs --check` fails when a written file is out of date, when a text colour drops under 4.5 to 1, when a page or app sets a colour or font for itself, when it uses a name nothing defines, or when it draws the mark its own way. `scripts/e2e-web-check.mjs` runs it too, so CI does. A colour that is a fact and not a choice, like a cable's insulation, says so with a `not-look:` comment.

For a surface, use a surface token. For light on top of one, use a wash, from `wash-1` (faint) to `wash-6` (strong). On paper the same names turn to ink.

## What isn't built yet

`web/design/screens.html` shows whole screens and every control at work. Some of what it draws is ahead of the apps. Those screens and cards say so, from the list in `web/design/ahead.js`. Take a line out when the thing gets built. The largest are the page of boards, people beside you, a trace you can pick up again, an agent's change that waits for you, floating panels and changing the shortcuts.
