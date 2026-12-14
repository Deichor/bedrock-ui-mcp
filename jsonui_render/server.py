"""The MCP tools: a thin layer over setup.py and engine.py."""

import io
import json
import tempfile
import time
from pathlib import Path

import anyio
from PIL import Image as Picture

from jsonui_render import engine, setup
from jsonui_render.paths import cache

try:  # mcp 2.x
    from mcp.server.mcpserver import Context, Image, MCPServer
except ImportError:  # mcp 1.x
    from mcp.server.fastmcp import Context, FastMCP as MCPServer, Image

# Clients shrink bigger pictures anyway; the file on disk keeps its full size.
MAX_SIDE = 1568

server = MCPServer("jsonui-render")


def _out(out: str) -> Path:
    if out:
        return Path(out)
    base = Path(tempfile.gettempdir()) / "jsonui-render"
    base.mkdir(exist_ok=True)
    return Path(tempfile.mkdtemp(prefix=time.strftime("%H%M%S-"), dir=base))


def _form_file(form: dict | str, out: Path) -> str:
    """The engine reads files; a form given as JSON is written next to its picture."""
    if isinstance(form, str) and not form.lstrip().startswith("{"):
        return form
    path = out / "form.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(form if isinstance(form, str) else json.dumps(form), encoding="utf-8")
    return str(path)


def _preview(png: str):
    with Picture.open(png) as picture:
        picture = picture.convert("RGB")
        picture.thumbnail((MAX_SIDE, MAX_SIDE))
        data = io.BytesIO()
        picture.save(data, "PNG")
    return Image(data=data.getvalue(), format="png").to_image_content()


def _report(path: str) -> dict:
    return json.loads(Path(path).read_text(encoding="utf-8"))


def _compact(value) -> str:
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


@server.tool(name="setup")
async def setup_tool(ctx: Context, accept_minecraft_eula: bool = False, jobs: int = 0, wait_seconds: int = 45) -> str:
    """Build the engine (once, and again after the repo is updated). Needs git and Rust on PATH.

    Downloads Cinnabar's source and Mojang's bedrock-samples pack, then compiles for several minutes in the
    background. Returns after `wait_seconds` with the progress; call it again until it says ready.
    `accept_minecraft_eula`: ask the user first; the samples pack is covered by https://www.minecraft.net/eula.
    `jobs`: how many compile jobs at once, 0 for one per core.
    """
    here = cache()
    if setup.missing(here) is None:
        return f"ready: {here.binary}"
    if not setup.running(here):
        if not accept_minecraft_eula and not here.vanilla_ui.exists():
            return setup.NEEDS_EULA
        setup.start(here, jobs or None)
        await anyio.sleep(3)
    deadline = time.monotonic() + wait_seconds
    while setup.running(here) and time.monotonic() < deadline:
        state = setup.read_state(here)
        done = setup.STEPS.index(state["step"]) if state["step"] in setup.STEPS else 0
        await ctx.report_progress(done, len(setup.STEPS), f"{state['step']}: {state['detail']}")
        await anyio.sleep(1)
    if setup.missing(here) is None:
        return f"ready: {here.binary}"
    return f"{setup.describe(setup.read_state(here))}\nlog: {here.log}"


@server.tool()
def render_form(form: dict | str, packs: list[str], size: str = "pc-1080p", rules: str = "all", out: str = "") -> list:
    """Draw one server form. Returns the picture and a report.

    `form`: the form JSON a server sends (type form, modal or custom_form), or the path of a file with it.
    `packs`: resource pack folders or .mcpack files, lowest first; the last one wins.
    `size`: pc-1080p, pc-1440p, pc-4k, android, iphone, WIDTHxHEIGHT or WIDTHxHEIGHT@GUI_SCALE.
    `rules`: retail rules to apply: all, none, a list (a,b) or all but some (-a,-b); see list_rules.
    The report has every text with its box, missing textures, control counts and tappable areas. Boxes are
    [x, y, width, height] in GUI px.
    """
    folder = _out(out)
    line = engine.render([_form_file(form, folder)], packs, folder, [size], rules)[-1]
    if "error" in line:
        raise engine.EngineError(line["error"])
    return [_preview(line["png"]), _compact({"png": line["png"], **_report(line["report"])})]


@server.tool()
def render_forms(forms: str, packs: list[str], out: str, sizes: list[str] | None = None, only: list[str] | None = None,
                 rules: str = "all") -> str:
    """Draw every form file of a folder at every size, into `out/<size>/<form>.png` with a .json report beside it.

    `forms`: a folder of *.json files, each the form JSON a server sends, or {"form": ..., "ids": [...]}.
    `only`: form names to draw; a* matches a prefix. Other arguments as in render_form.
    Returns what was drawn, with the forms that failed, miss textures or hit a retail rule called out.
    """
    lines = engine.render([forms], packs, Path(out), sizes or ["pc-1080p"], rules, only or [])
    problems = []
    for line in lines:
        name = f"{line['screen']}/{line['form']}"
        if "error" in line:
            problems.append({"form": name, "error": line["error"]})
            continue
        missing = _report(line["report"])["textures"]["missing"]
        if missing:
            problems.append({"form": name, "missing_textures": missing})
    drawn = [line["png"] for line in lines if "png" in line]
    hits = _report(lines[0]["report"])["rules"]["hits"] if drawn and "report" in lines[0] else []
    return _compact({"drawn": len(drawn), "out": str(Path(out)), "problems": problems, "rule_hits": hits})


@server.tool()
def interact(form: dict | str, packs: list[str], actions: list[str], size: str = "pc-1080p", touch: bool = False,
             rules: str = "all", out: str = "") -> list:
    """Open a form, tap and scroll it, and see what the client draws and sends. Returns the last frame and a report.

    `actions`, in order: "tap:TARGET" or "scroll:LINES@TARGET" (positive scrolls down). TARGET is an index into
    the form's buttons or elements, an id from the form file, a button's exact text, or "x,y" in GUI px.
    The report's "interaction" lists each step with the answers sent, and every frame's file.
    Other arguments as in render_form.
    """
    folder = _out(out)
    line = engine.interact(_form_file(form, folder), packs, folder, actions, size, touch, rules)
    report = _report(line["report"])
    return [_preview(report["interaction"]["frames"][-1]["png"]), _compact(report)]


@server.tool()
def list_rules() -> str:
    """The retail rules: what the real client does that the engine does not, and how we know."""
    return _compact(engine.rules())


def main() -> None:
    server.run()
