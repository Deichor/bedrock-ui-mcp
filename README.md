# jsonui-render-mcp

An MCP server that draws Minecraft Bedrock **server forms** from a resource pack's JSON UI, without the
game, a server or a device. Give it a form's JSON and your packs; it returns the picture and a report of
what is on it. It can also tap and scroll the form and tell you what the client would send.

![The example form, drawn by this tool](docs/harbor.png)

The drawing is done by the JSON UI engine of [Cinnabar](https://github.com/cinnabar-mc/cinnabar), an open
Bedrock client. This repo adds a small headless program around it, a few patches, rules for known
differences from the real client, and the MCP tools.

Cinnabar's license allows **noncommercial use only**, see [Licensing](#licensing).

## Install

You need Python 3.10+, git and [Rust through rustup](https://rustup.rs). On Windows Rust also needs the
Visual Studio C++ build tools. On Linux install what Cinnabar builds with: `libwayland-dev
libxkbcommon-dev libasound2-dev libudev-dev`.

    git clone https://github.com/Deichor/jsonui-render-mcp
    cd jsonui-render-mcp
    pip install -e .
    jsonui-render setup --accept-eula

Keep the clone: the engine is built from it. Then register the server with your MCP client, for Claude
Code:

    claude mcp add jsonui-render -- jsonui-render serve

or in a JSON config:

```json
{"mcpServers": {"jsonui-render": {"command": "jsonui-render", "args": ["serve"]}}}
```

### What setup does

1. Checks that git and cargo are there.
2. Downloads Cinnabar's source at a pinned commit from GitHub.
3. Applies the files in `patches/` and copies `engine/` into it.
4. Builds both with cargo. Rustup downloads the Rust version Cinnabar asks for, and cargo its crates.
5. Downloads Mojang's [bedrock-samples](https://github.com/Mojang/bedrock-samples) release that Cinnabar
   pins and compiles its UI, texts and textures for the engine. The
   [Minecraft EULA](https://www.minecraft.net/eula) covers these files, so setup stops until you accept it.

Everything goes into `~/.cache/jsonui-render`, or the folder in `JSONUI_RENDER_HOME` (set it in the MCP
client's `env` for this server too). It takes about
2.5 GB; `build/` in it can be deleted afterwards, the next setup then compiles everything again. The first
build takes several minutes and runs at low priority; `--jobs 4` limits it further.

Run setup again after updating this repo. It repeats only what changed. If a step fails it says which, and
`setup.log` in the same folder has the full output. `jsonui-render status` shows where it is.

The MCP tool `setup` does the same in the background, so a client's timeout does not stop it.

## Tools

| Tool | What it does |
|---|---|
| `setup` | builds the engine; call it again to follow the progress |
| `render_form` | draws one form; returns the picture and the report |
| `render_forms` | draws a folder of forms at one or more sizes into a folder; returns a summary |
| `interact` | opens a form, taps and scrolls; returns the last frame and what was sent |
| `render_control` | draws one control by name, your own or a vanilla one |
| `list_controls` | the controls your packs define, and pack files the client would skip |
| `list_rules` | the retail rules |

The same without an MCP client:

    jsonui-render render examples/forms --pack examples/pack --size pc-1080p --size android --out out
    jsonui-render interact examples/forms/harbor.json --pack examples/pack --do tap:trade --out out/tap
    jsonui-render render --control server_form.harbor_face --props '{"size": [200, 30], "$face": "textures/ui/harbor/plank"}' --pack examples/pack --out out
    jsonui-render controls --pack examples/pack

## Input

**Packs** are folders or `.mcpack` / `.zip` files, lowest first: when two packs have the same file, the
later one wins. Encrypted packs cannot be read, `.mcaddon` files have to be unpacked, and subpacks are
ignored.

**Forms** are the JSON a server sends in a form request, with `type` `form` (action), `modal` or
`custom_form`:

```json
{"type": "form", "title": "Old Harbor", "content": "", "buttons": [{"text": "Set sail"}, {"text": "Trade"}]}
```

A form file may wrap that to name its buttons or elements. The names are only for you: the report shows
them and `interact` takes them as targets.

```json
{"ids": ["sail", "trade"], "form": {"type": "form", "...": "..."}}
```

For `render_forms`, put one such file per form in a folder; the file name is the form's name.

**Sizes** are `pc-1080p`, `pc-1440p`, `pc-4k`, `android` (2400x1080), `iphone` (2532x1170), any
`WIDTHxHEIGHT`, or `WIDTHxHEIGHT@SCALE` with a GUI scale from 1 to 8. A scale too big for the screen is
lowered, as on desktop; the report has the one that was used.

**Steps** for `interact` are `tap:TARGET` and `scroll:LINES@TARGET` (positive scrolls down). A target is a
button or element by its place (`0` is the first), its id, its exact text, or a point `x,y` in GUI px.

## The report

Boxes are `[x, y, width, height]` in GUI px.

| Field | |
|---|---|
| `screen` | size in pixels and GUI px, GUI scale |
| `texts` | every label: text, box, line count, top and bottom of each line's ink |
| `textures.missing` | textures no pack has; they are drawn white |
| `controls` | `bound`: controls after bindings, `drawn`: things drawn. Compare between your own builds |
| `tappable` | buttons, toggles, sliders, inputs and scroll areas, with the form index they belong to |
| `rules` | the retail rules that were on, and what they changed in your packs |
| `pack_notes` | pack files with syntax errors, or that no `_ui_defs.json` lists, which the client skips |

## Retail rules

The real client does some things Cinnabar does not. Each one we know is a rule in
[`engine/src/rules`](engine/src/rules/mod.rs) with the evidence for it. All are on by default. Every tool
that draws takes `rules`: `all`, `none`, a list to use (`a,b`) or a list to leave out (`-a,-b`).

| Rule | What the game does |
|---|---|
| `read-minus-read-texture` | a `#texture` binding like `(('%.9s' * #x) - ('%.4s' * #x))` draws the missing texture |
| `smooth-font-size` | size and position of a pack's smooth font glyphs |
| `smooth-line-pitch` | distance between the lines of `font_type: "smooth"` labels |

To add one: add a `Rule` in `engine/src/rules/mod.rs` saying what the game does and how you know (best: a
screenshot compared with the render), list it in `ALL`, check `rules.on(&YOUR_RULE)` where it applies, add
a test, and run setup again. If it needs a hook inside Cinnabar, add a patch to `patches/` and a row to its
[NOTICE](patches/NOTICE.md).

## How close it is

Compared with 4K screenshots of one custom form with a smooth font (December 2026), with the rules on:
panels and rows have the same size, text is within 1 % of its size and 1 px of its height on the screen,
and sits about 5 px (under 1 GUI px) further right. That is one screen; others may differ.

Known gaps:

- Minecraft's own bitmap font is not drawn; Cinnabar's look-alike is. Widths can differ a little.
- Real phones use their own GUI scale and design size. `android` and `iphone` have the right pixels but
  follow the desktop rule.
- The world, blur and menu behind a form are a flat colour.
- A missing texture is white here and magenta and black in the game, except where a rule says so.
- Smooth font pages are drawn for an MSDF distance range of 2 px, since the files do not say theirs.
- Only server forms are drawn, not the HUD, chests or other screens.
- `render_control` puts a control outside its parent, so data from a collection is missing.

When the game and this tool disagree, the game is right.

## Layout

One repo, one server. The Python side starts things; the Rust side draws.

    jsonui_render/       server.py (MCP tools), cli.py, engine.py (runs the engine),
                         setup.py (builds it), paths.py, process.py
    engine/src/          packs.rs, forms.rs, screen.rs   input
                         client.rs, render.rs            one simulated client, pictures
                         fonts/                          the packs' glyph sheets and smooth pages
                         rules/                          retail rules
                         interact/                       taps and scrolls
                         controls.rs                     listing controls, drawing one alone
                         report.rs                       the report
                         cli.rs                          the commands engine.py calls
    patches/             our changes to Cinnabar, applied by setup
    examples/            a made-up pack and three forms

Tests:

    pip install -e .[test]
    pytest                        # the end-to-end tests are skipped until setup was run
    jsonui-render setup --test    # also runs the engine's unit tests

To change a patch, edit the checkout in `~/.cache/jsonui-render/cinnabar`, build it with
`jsonui-render setup --keep-edits`, and save your part of `git diff` to a file in `patches/`.

## Dropped from 0.1

The old Python renderer is gone, and with it `setup_samples`, `check_anchors`, `list_screens` and the pack
dump format (`controls.json`, `screens.json`). Packs are now read as they ship. `render_form` replaces
`render_screen`, and `list_controls` replaces `list_screens`.

## Licensing

- Cinnabar is under the
  [PolyForm Noncommercial License 1.0.0](https://polyformproject.org/licenses/noncommercial/1.0.0). Setup
  downloads it from its own repository; its source is not in this one. The engine you build contains it,
  so that engine, and what you do with it, falls under that license: noncommercial use only. The files in
  `patches/` change it, see [patches/NOTICE.md](patches/NOTICE.md).
- Nothing from Mojang is in this repo. Setup downloads the bedrock-samples pack from Mojang under the
  Minecraft EULA, and it stays on your machine.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
