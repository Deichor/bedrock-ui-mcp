# Usage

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

Images named by URL (`"type": "url"`) are downloaded, as in the game.

For `render_forms`, put one such file per form in a folder; the file name is the form's name.

**Sizes** are `pc-1080p`, `pc-1440p`, `pc-4k`, `android` (2400x1080), `iphone` (2532x1170), any
`WIDTHxHEIGHT`, or `WIDTHxHEIGHT@SCALE` with a GUI scale from 1 to 8. A scale too big for the screen is
lowered, as on desktop; the report has the one that was used.

## Playing a form

**Steps** for `interact`, in order:

| Step | |
|---|---|
| `tap:TARGET` | press, and let go 80 ms later |
| `hold:MS@TARGET` | the same with your own time |
| `scroll:LINES@TARGET` | the mouse wheel over the target, or over the middle of the screen without one; positive scrolls down |
| `drag:DX,DY@TARGET` | a slider, or with a finger a list |
| `type:TEXT` | into the text box tapped before |
| `key:NAME` | `esc` `enter` `tab` `up` `down` `left` `right` `backspace` |
| `close` | the same as `key:esc` |
| `wait:MS`, `frame:NAME` | let time pass; save a frame under a name |

A target is a button or element by its place (`0` is the first), its id, its exact text, a control's name, or
a point `x,y` in GUI px. One that is covered or scrolled out of view is an error, as a player could not reach
it. Packs whose font redraws letters under other codes have other characters on screen, so use ids there.

The output folder gets numbered frames, `report.json` and, when asked for, `animation.gif`. `interaction` in
the report has the steps, every sound with its volume and pitch, when each form answered and left, and
`final_answer`: `raw` is the exact text the client sends, `null` when the player closed the form.

**A script file** adds the rest; `--script` on the command line, arguments of the same meaning in the tool:

```json
{
  "actions": ["tap:trade", "wait:400", "tap:Stay"],
  "frames": [0, 80, 120, 160],
  "animation": {"fps": 25, "width": 960},
  "next": {"harbor": [{"answer": 1, "open": "leave"}], "leave": [{"closed": true, "open": "harbor"}]},
  "server_delay_ms": 60
}
```

`frames` are milliseconds after the start of each step. `next` plays the server: for each form the first
entry that fits its answer opens another of the given forms. An entry asks for the whole `answer`, one value
of a custom form (`"element": "music", "is": true`), `"closed": true`, or nothing to always fit.

**Touch.** `android`, `iphone` and `--touch` build the parts packs keep for phones (`$touch`), and lists
scroll by dragging.

## The report

Boxes are `[x, y, width, height]` in GUI px.

| Field | |
|---|---|
| `screen` | size in pixels and GUI px, GUI scale |
| `texts` | every label: text, box, line count, top and bottom of each line's ink |
| `textures.missing` | textures no pack has, drawn white, and image URLs that could not be downloaded |
| `controls` | `bound`: controls after bindings, `drawn`: things drawn. Compare between your own builds |
| `tappable` | buttons, toggles, sliders, inputs and scroll areas, with the form index they belong to |
| `rules` | the retail rules that were on, and what they changed in your packs |
| `pack_notes` | pack files with syntax errors, or that no `_ui_defs.json` lists, which the client skips |

## Command line

Everything works without an MCP client too:

    bedrock-ui render examples/forms --pack examples/pack --size pc-1080p --size android --out out
    bedrock-ui interact examples/forms/harbor.json --pack examples/pack --do tap:trade --out out/tap
    bedrock-ui interact examples/forms/harbor.json examples/forms/leave.json --pack examples/pack \
        --pack examples/press-pack --script examples/play/trade.json --out out/trade
    bedrock-ui render --control server_form.harbor_face --props '{"size": [200, 30], "$face": "textures/ui/harbor/plank"}' --pack examples/pack --out out
    bedrock-ui controls --pack examples/pack
