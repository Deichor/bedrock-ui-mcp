"""Runs the built engine. It prints one JSON document per line; see engine/src/cli.rs."""

import json
import subprocess
from collections import deque
from collections.abc import Callable, Iterable
from pathlib import Path
from threading import Thread

from bedrock_ui_mcp import process, setup
from bedrock_ui_mcp.paths import cache


class EngineError(Exception):
    pass


def _command() -> list[str]:
    problem = setup.missing(cache())
    if problem:
        raise EngineError(problem)
    return [str(cache().binary)]


def run(args: Iterable[str], on_line: Callable[[dict], None] = lambda _: None) -> list[dict]:
    """Every line the engine printed. Raises if it is not built, reports an error or crashes."""
    child = subprocess.Popen(
        [*_command(), *map(str, args)],
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding="utf-8", errors="replace",
        **process.options(),
    )
    # drained on its own thread, so a chatty engine cannot fill the pipe and hang
    tail: deque[str] = deque(maxlen=15)
    drain = Thread(target=lambda: tail.extend(child.stderr), daemon=True)
    drain.start()
    lines = []
    for text in child.stdout:
        try:
            line = json.loads(text)
        except ValueError:
            continue
        lines.append(line)
        on_line(line)
    code = child.wait()
    drain.join(timeout=5)
    if code != 0:
        said = lines[-1].get("error") if lines else None
        raise EngineError(said or f"the engine stopped with code {code}:\n{''.join(tail).strip()}")
    return lines


def _common(packs: Iterable[str], rules: str, out: Path) -> list[str]:
    return [*(a for p in packs for a in ("--pack", p)), "--rules", rules, "--out", str(out)]


def render(forms: Iterable[str], packs: Iterable[str], out: Path, sizes: Iterable[str],
           rules: str = "all", only: Iterable[str] = (), control: str = "",
           props: dict | None = None, on_line: Callable[[dict], None] = lambda _: None) -> list[dict]:
    args = ["render", *_common(packs, rules, out)]
    args += [a for f in forms for a in ("--form", f)]
    args += [a for s in sizes for a in ("--size", s)]
    args += [a for o in only for a in ("--only", o)]
    if control:
        args += ["--control", control, "--props", json.dumps(props or {})]
    return run(args, on_line)


def interact(forms: Iterable[str], packs: Iterable[str], out: Path, actions: Iterable[str], size: str,
             touch: bool = False, rules: str = "all", script: Path | None = None) -> dict:
    """Opens the first form; `script` is a file as engine/src/interact/script.rs reads it."""
    args = ["interact", *_common(packs, rules, out), "--size", size]
    args += [a for f in forms for a in ("--form", f)]
    args += [a for action in actions for a in ("--do", action)]
    if script:
        args += ["--script", str(script)]
    if touch:
        args.append("--touch")
    return run(args)[-1]


def controls(packs: Iterable[str], contains: str = "", vanilla: bool = False) -> dict:
    """`{"controls": [{name, type, base}], "notes": [...]}`."""
    args = ["controls", *(a for p in packs for a in ("--pack", p)), "--filter", contains]
    return run(args + (["--vanilla"] if vanilla else []))[-1]


def rules() -> list[dict]:
    return run(["rules"])[-1]["rules"]
