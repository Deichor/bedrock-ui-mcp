# Development

## What setup does

1. Checks that git and cargo are there.
2. Downloads Cinnabar's source at a pinned commit from GitHub.
3. Applies the files in `patches/` and copies `engine/` into it.
4. Builds both with cargo. Rustup downloads the Rust version Cinnabar asks for, and cargo its crates.
5. Downloads Mojang's [bedrock-samples](https://github.com/Mojang/bedrock-samples) release that Cinnabar
   pins and compiles its UI, texts and textures for the engine. The
   [Minecraft EULA](https://www.minecraft.net/eula) covers these files, so setup stops until you accept it.

Everything goes into `~/.cache/bedrock-ui`, or the folder in `BEDROCK_UI_HOME` (set it in the MCP
client's `env` for this server too). It takes about
2.5 GB; `build/` in it can be deleted afterwards, the next setup then compiles everything again. The first
build takes several minutes and runs at low priority; `--jobs 4` limits it further.

Run setup again after updating this repo. It repeats only what changed. If a step fails it says which, and
`setup.log` in the same folder has the full output. `bedrock-ui status` shows where it is.

The MCP tool `setup` does the same in the background, so a client's timeout does not stop it.

## Layout

One repo, one server. The Python side starts things; the Rust side draws.

    bedrock_ui_mcp/      server.py (MCP tools), cli.py, engine.py (runs the engine),
                         setup.py (builds it), paths.py, process.py
    engine/src/          packs.rs, forms.rs, screen.rs   input
                         client.rs, render.rs            one simulated client, pictures
                         fonts/                          the packs' glyph sheets and smooth pages
                         rules/                          retail rules
                         interact/                       playing a form: script.rs (steps), session.rs (open, leaving,
                                                         closed), input.rs, target.rs, exit.rs, record.rs (frames, GIF)
                         controls.rs                     listing controls, drawing one alone
                         report.rs                       the report
                         cli.rs                          the commands engine.py calls
    patches/             our changes to Cinnabar, applied by setup
    examples/            two made-up packs, three forms and a script

Tests:

    pip install -e .[test]
    pytest                        # the end-to-end tests are skipped until setup was run
    bedrock-ui setup --test       # also runs the engine's unit tests

To change a patch, edit the checkout in `~/.cache/bedrock-ui/cinnabar`, build it with
`bedrock-ui setup --keep-edits`, and save your part of `git diff` to a file in `patches/`.

## Dropped from 0.1

This was `jsonui-render-mcp`. The old Python renderer is gone, and with it `setup_samples`, `check_anchors`, `list_screens` and the pack
dump format (`controls.json`, `screens.json`). Packs are now read as they ship. `render_form` replaces
`render_screen`, and `list_controls` replaces `list_screens`.
