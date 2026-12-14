# bedrock-ui-mcp

See and click your Minecraft Bedrock menus without opening the game. This MCP server takes a server form
and your resource packs, draws the menu as the client would, and can press its buttons.

![Pressing a button in the example menu opens the next one](docs/harbor.gif)

> **Noncommercial use only.** The drawing engine is [Cinnabar](https://github.com/cinnabar-mc/cinnabar),
> an open Bedrock client under the PolyForm Noncommercial License. See [License](#license).

## What you can ask for

- "Draw `shop.json` with my pack at phone and 4K size. Does any text leave its box?"
- "Which textures are missing in this menu?"
- "Press Trade, then Stay. What does the client send, and which sounds play?"
- "Draw every form in `forms/` and list the ones with problems."

## Install

You need Python 3.10+, git and [Rust](https://rustup.rs). Windows also needs the Visual Studio C++ build
tools, Linux a C compiler and Python's venv (`sudo apt install build-essential python3-venv` on Ubuntu).

    git clone https://github.com/Deichor/bedrock-ui-mcp
    cd bedrock-ui-mcp
    pip install -e .
    bedrock-ui setup --accept-eula
    claude mcp add bedrock-ui -- bedrock-ui serve

On most Linux systems pip only installs into a virtual environment. Make one before `pip install`, and
give the MCP client the full path, since it does not know the environment:

    python3 -m venv .venv && source .venv/bin/activate
    claude mcp add bedrock-ui -- "$PWD/.venv/bin/bedrock-ui" serve

Setup downloads Cinnabar and Mojang's public UI files and builds the engine, which takes a while and about
2.5 GB. `--accept-eula` means you accept the [Minecraft EULA](https://www.minecraft.net/eula) for Mojang's
files. Keep the clone, the engine is built from it.

Try it without an MCP client:

    bedrock-ui render examples/forms --pack examples/pack --size android --out out

## Tools

| Tool | What it does |
|---|---|
| `setup` | builds the engine and shows the progress |
| `render_form` | draws one form; returns the picture and a report |
| `render_forms` | draws a folder of forms at several sizes |
| `interact` | taps, scrolls, drags and types; returns the last picture, the sounds and the client's answer |
| `render_control` | draws a single control |
| `list_controls` | lists the controls in your packs |
| `list_rules` | lists the known quirks of the real client that are copied |

The report has the box of every text, missing textures, the number of controls and everything that can be
tapped. Form files, screen sizes and scripts are described in [docs/usage.md](docs/usage.md).

## How accurate is it?

In a comparison with 4K screenshots of one menu, panels had the same size and text was within 1 %. Cinnabar
does not copy every quirk of the real client, so this project adds the ones we found as
[rules](docs/rules.md).

It only draws server forms, not the HUD or chests. Minecraft's own pixel font is a look-alike, and some
touch behaviour is assumed. The [full list of gaps](docs/accuracy.md) is short and worth reading. When the
game and this tool disagree, the game is right.

## License

- The engine you build contains Cinnabar, so it falls under the
  [PolyForm Noncommercial License 1.0.0](https://polyformproject.org/licenses/noncommercial/1.0.0). Its
  source is not in this repo; our changes to it are in [patches/](patches/NOTICE.md).
- Nothing from Mojang is in this repo. Setup downloads those files to your machine.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.

Working on the code? See [docs/development.md](docs/development.md).
