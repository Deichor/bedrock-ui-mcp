"""The MCP tools: a thin layer over setup.py and engine.py."""

import functools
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
    from mcp.server.mcpserver.exceptions import ToolError
except ImportError:  # mcp 1.x
    from mcp.server.fastmcp import Context, FastMCP as MCPServer, Image
    from mcp.server.fastmcp.exceptions import ToolError

# Clients shrink bigger pictures anyway; the file on disk keeps its full size.
MAX_SIDE = 1568

server = MCPServer("jsonui-render")


def tool(function):
    """Registers a tool whose expected errors reach the client as their message (mcp 2 hides others)."""
    @functools.wraps(function)
    def call(*args, **kwargs):
        try:
            return function(*args, **kwargs)
        except (engine.EngineError, OSError) as error:
            raise ToolError(str(error)) from error

    return server.tool()(call)


def _out(out: str) -> Path:
    if out:
        return Path(out)
    base = Path(tempfile.gettempdir()) / "jsonui-render"
    base.mkdir(exist_ok=True)
    return Path(tempfile.mkdtemp(prefix=time.strftime("%H%M%S-"), dir=base))


def _form_file(form: dict | str, out: Path, name: str = "") -> str:
    """The engine reads files and names a form after its file; a form given as JSON is written next to its picture."""
    if isinstance(form, str) and not form.lstrip().startswith("{"):
        if name in ("", Path(form).stem):
            return form
        form = Path(form).read_text(encoding="utf-8-sig")
    path = out / f"{name or 'form'}.json"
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


def _drawn(line: dict) -> list:
    if "error" in line:
        raise engine.EngineError(line["error"])
    return [_preview(line["png"]), _compact({"png": line["png"], **_report(line["report"])})]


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
        try:
            await anyio.to_thread.run_sync(setup.start, here, jobs or None)
        except setup.SetupError as error:
            raise ToolError(str(error)) from error
    deadline = time.monotonic() + wait_seconds
    while setup.running(here) and time.monotonic() < deadline:
        state = setup.read_state(here)
        done = setup.STEPS.index(state["step"]) if state["step"] in setup.STEPS else 0
        await ctx.report_progress(done, len(setup.STEPS), f"{state['step']}: {state['detail']}")
        await anyio.sleep(1)
    if setup.missing(here) is None:
        return f"ready: {here.binary}"
    return f"{setup.describe(setup.read_state(here))}\nlog: {here.log}"


@tool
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
    return _drawn(engine.render([_form_file(form, folder)], packs, folder, [size], rules)[-1])


@tool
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
        name = "/".join(filter(None, (line.get("screen"), line["form"])))
        if "error" in line:
            problems.append({"form": name, "error": line["error"]})
            continue
        missing = _report(line["report"])["textures"]["missing"]
        if missing:
            problems.append({"form": name, "missing_textures": missing})
    drawn = [line["png"] for line in lines if "png" in line]
    # rules and pack notes are about the packs, so every report has the same ones
    first = next((_report(line["report"]) for line in lines if "report" in line), None)
    about_packs = {"rule_hits": first["rules"]["hits"], "pack_notes": first["pack_notes"]} if first else {}
    return _compact({"drawn": len(drawn), "out": str(Path(out)), "problems": problems, **about_packs})


@tool
def render_control(control: str, packs: list[str], props: dict | None = None, form: dict | str | None = None,
                   size: str = "pc-1080p", rules: str = "all", out: str = "") -> list:
    """Draw one control by name, e.g. "common_dialogs.main_panel_no_buttons", on an otherwise empty screen.

    `props`: properties set on it, such as {"size": [200, 30], "$button_text": "Play"}. A control whose $variables
    are normally given by its parent needs them here.
    `form`: optional form JSON or file whose data the control's global bindings read (#title_text, ...).
    A control that expects to sit inside a collection has no row of its own here and draws without its data.
    Other arguments as in render_form.
    """
    folder = _out(out)
    forms = [_form_file(form, folder)] if form else []
    line = engine.render(forms, packs, folder, [size], rules, control=control, props=props)[-1]
    return _drawn(line)


@tool
def list_controls(packs: list[str], contains: str = "", vanilla: bool = False) -> str:
    """The controls the packs define or change, as {name, type, base}, and notes on pack files the client skips.

    `contains`: part of the name. `vanilla`: list the vanilla UI's controls too (thousands, so use `contains`).
    """
    return _compact(engine.controls(packs, contains, vanilla))


@tool
def interact(form: dict | str, packs: list[str], actions: list[str], size: str = "pc-1080p", touch: bool = False,
             rules: str = "all", out: str = "", frames_ms: list[int] | None = None, animation: bool = False,
             other_forms: dict[str, dict | str] | None = None, next_forms: dict[str, list[dict]] | None = None,
             server_delay_ms: int = 0) -> list:
    """Open a form, play it like a player and see what the client draws and sends. Returns the last frame and a report.

    `actions`, in order: tap:TARGET, hold:MS@TARGET, scroll:LINES[@TARGET] (positive scrolls down),
    drag:DX,DY@TARGET (a slider, or a finger scrolling a list), wait:MS, type:TEXT (tap the text box first),
    key:NAME (esc, enter, tab, up, down, left, right, backspace), close (the same as key:esc), frame:NAME.
    TARGET is an id from the form file, an index into the form's buttons or elements, a button's exact text, a
    control's name, any text on screen, or "x,y" in GUI px. android and iphone always use touch.
    `frames_ms`: when to save frames after each tap, scroll, drag or key. `animation`: also save the run as a GIF.
    To walk through several forms, give the ones that can open in `other_forms` by name and say when in
    `next_forms`: form name -> a list of {"open": NAME} with any of "answer" (the whole answer), "element" and "is"
    (one value of a custom form), or "closed": true. The first match opens. The first form's name is its file name
    without extension, or "form" when given as JSON.
    The report's "interaction" has the steps, the sounds and answers with their times, "final_answer" (its "raw" is
    the exact text sent, null when the form was closed) and every frame's file.
    Other arguments as in render_form.
    """
    folder = _out(out)
    forms = [_form_file(form, folder)]
    for name, other in (other_forms or {}).items():
        if name == Path(forms[0]).stem:
            raise ToolError(f"other_forms: {name!r} is already the name of the first form")
        forms.append(_form_file(other, folder, name))
    script = {"next": next_forms or {}, "server_delay_ms": server_delay_ms}
    if frames_ms is not None:
        script["frames"] = frames_ms
    if animation:
        script["animation"] = {}
    path = folder / "script.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(script), encoding="utf-8")
    line = engine.interact(forms, packs, folder, actions, size, touch, rules, path)
    report = _report(line["report"])
    return [_preview(report["interaction"]["frames"][-1]["png"]), _compact(report)]


@tool
def list_rules() -> str:
    """The retail rules: what the real client does that the engine does not, and how we know."""
    return _compact(engine.rules())


def main() -> None:
    server.run()
