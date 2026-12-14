"""The same tools without an MCP client: `jsonui-render setup|render|interact|controls|rules|serve`."""

import argparse
import json
import sys
from pathlib import Path

from jsonui_render import engine, setup
from jsonui_render.paths import cache


def _parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="jsonui-render", description="Draws Minecraft Bedrock server forms offline.")
    commands = parser.add_subparsers(dest="command", required=True)

    s = commands.add_parser("setup", help="build the engine, or bring it up to date")
    s.add_argument("--accept-eula", action="store_true", help=f"you accept the Minecraft EULA ({setup.EULA})")
    s.add_argument("--jobs", type=int, help="cargo jobs (default: one per core)")
    s.add_argument("--keep-edits", action="store_true", help="build the Cinnabar checkout as it is, without our patches")

    s.add_argument("--test", action="store_true", help="also run the engine's unit tests")

    commands.add_parser("status", help="how far setup is")
    commands.add_parser("rules", help="list the retail rules")
    commands.add_parser("serve", help="run the MCP server on stdin/stdout")

    r = commands.add_parser("render", help="draw forms into a folder")
    r.add_argument("forms", nargs="*", help="form files or folders of them")
    r.add_argument("--control", default="", help="draw only this namespace.control, with the form (if any) as its data")
    r.add_argument("--props", type=json.loads, help='JSON properties set on that control, e.g. {"size": [100, 20], "$x": 1}')
    r.add_argument("--size", action="append", help="repeat for more sizes (default: pc-1080p)")
    r.add_argument("--only", action="append", default=[], help="form names, comma separated; a* matches a prefix")

    i = commands.add_parser("interact", help="tap, scroll and type on a form, and follow the forms it opens")
    i.add_argument("forms", nargs="+", help="the form to open first, then the ones its answers can open")
    i.add_argument("--do", action="append", default=[], metavar="ACTION",
                   help="tap:TARGET, hold:MS@TARGET, scroll:LINES[@TARGET], drag:DX,DY@TARGET, wait:MS, type:TEXT, key:NAME, "
                        "close or frame:NAME; repeat")
    i.add_argument("--script", type=Path, help="JSON with actions, frames, animation, next, server_delay_ms, touch")
    i.add_argument("--size", default="pc-1080p")
    i.add_argument("--touch", action="store_true")

    c = commands.add_parser("controls", help="list the controls packs define")
    c.add_argument("--filter", default="", help="part of the name")
    c.add_argument("--vanilla", action="store_true", help="vanilla's controls too")

    for p in (r, i, c):
        p.add_argument("--pack", action="append", default=[], help="pack folder or .mcpack, lowest first; repeat")
    for p in (r, i):
        p.add_argument("--out", type=Path, required=True)
        p.add_argument("--rules", default="all", help="all, none, a,b or -a,-b (write --rules=-a)")
    return parser


def main() -> None:
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(errors="replace")
    args = _parser().parse_args()
    try:
        _run(args)
    except (setup.SetupError, engine.EngineError) as error:
        sys.exit(f"error: {error}")


def _print_render(line: dict) -> None:
    if "png" in line:
        print(line["png"], flush=True)
    elif "form" in line:
        print(f"{line['form']}: {line['error']}", flush=True)


def _run(args: argparse.Namespace) -> None:
    if args.command == "setup":
        setup.run(cache(), args.accept_eula, args.jobs, args.keep_edits, args.test,
                  progress=lambda step, detail: print(f"[{step}] {detail}", flush=True))
        print(f"ready: {cache().binary}")
    elif args.command == "status":
        print(setup.missing(cache()) or "ready")
        print(setup.describe(setup.read_state(cache())))
    elif args.command == "rules":
        for rule in engine.rules():
            print(f"{rule['id']}{'' if rule['in_all'] else ' (not in all)'}\n  {rule['what']}\n  Evidence: {rule['evidence']}")
    elif args.command == "controls":
        found = engine.controls(args.pack, args.filter, args.vanilla)
        for control in found["controls"]:
            print(f"{control['name']}  {control['type'] or '?'}" + (f"  @{control['base']}" if control["base"] else ""))
        for note in found["notes"]:
            print(f"! {note}")
    elif args.command == "serve":
        from jsonui_render.server import main as serve

        serve()
    elif args.command == "render":
        lines = engine.render(args.forms, args.pack, args.out, args.size or ["pc-1080p"], args.rules, args.only, args.control, args.props,
                              on_line=_print_render)
        if any("error" in line for line in lines):
            sys.exit(1)
    elif args.command == "interact":
        done = engine.interact(args.forms, args.pack, args.out, args.do, args.size, args.touch, args.rules, args.script)
        report = json.loads(Path(done["report"]).read_text(encoding="utf-8"))
        print(json.dumps(report["interaction"], indent=2))
