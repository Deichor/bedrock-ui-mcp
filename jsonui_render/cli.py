"""The same tools without an MCP client: `jsonui-render setup|render|interact|rules|serve`."""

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

    commands.add_parser("status", help="how far setup is")
    commands.add_parser("rules", help="list the retail rules")
    commands.add_parser("serve", help="run the MCP server on stdin/stdout")

    r = commands.add_parser("render", help="draw forms into a folder")
    r.add_argument("forms", nargs="+", help="form files or folders of them")
    r.add_argument("--size", action="append", help="repeat for more sizes (default: pc-1080p)")
    r.add_argument("--only", action="append", default=[], help="form names, comma separated; a* matches a prefix")

    i = commands.add_parser("interact", help="tap and scroll one form")
    i.add_argument("form")
    i.add_argument("--do", action="append", required=True, metavar="ACTION", help="tap:TARGET or scroll:LINES@TARGET; repeat")
    i.add_argument("--size", default="pc-1080p")
    i.add_argument("--touch", action="store_true")

    for p in (r, i):
        p.add_argument("--pack", action="append", default=[], help="pack folder or .mcpack, lowest first; repeat")
        p.add_argument("--out", type=Path, required=True)
        p.add_argument("--rules", default="all", help="all, none, a,b or -a,-b (write --rules=-a)")
    return parser


def main() -> None:
    args = _parser().parse_args()
    try:
        _run(args)
    except (setup.SetupError, engine.EngineError) as error:
        sys.exit(f"error: {error}")


def _run(args: argparse.Namespace) -> None:
    if args.command == "setup":
        setup.run(cache(), args.accept_eula, args.jobs, args.keep_edits,
                  progress=lambda step, detail: print(f"[{step}] {detail}", flush=True))
        print(f"ready: {cache().binary}")
    elif args.command == "status":
        print(setup.missing(cache()) or "ready")
        print(setup.describe(setup.read_state(cache())))
    elif args.command == "rules":
        for rule in engine.rules():
            print(f"{rule['id']}\n  {rule['what']}\n  Evidence: {rule['evidence']}")
    elif args.command == "serve":
        from jsonui_render.server import main as serve

        serve()
    elif args.command == "render":
        lines = engine.render(args.forms, args.pack, args.out, args.size or ["pc-1080p"], args.rules, args.only,
                              on_line=lambda line: print(line.get("png") or f"{line.get('form', '')}: {line['error']}", flush=True))
        if any("error" in line for line in lines):
            sys.exit(1)
    elif args.command == "interact":
        done = engine.interact(args.form, args.pack, args.out, args.do, args.size, args.touch, args.rules)
        report = json.loads(Path(done["report"]).read_text(encoding="utf-8"))
        print(json.dumps(report["interaction"], indent=2))
