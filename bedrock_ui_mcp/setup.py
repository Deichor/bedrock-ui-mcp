"""Builds the engine: clones Cinnabar at a pinned commit, patches it, builds, fetches vanilla assets."""

import hashlib
import json
import os
import shutil
import subprocess
import sys
import time
from collections import deque
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from pathlib import Path
from threading import Event, Thread

from bedrock_ui_mcp import process
from bedrock_ui_mcp.paths import CINNABAR_COMMIT, CINNABAR_URL, ENGINE_SOURCE, PATCHES, REPO, Cache, exe

STEPS = ["tools", "clone", "patch", "build", "assets"]
CARRIERS = "ui,lang,font,font-ten,font-seven,font-five,font-five-bold,font-smooth"
HEARTBEAT_SECONDS = 2
EULA = "https://www.minecraft.net/eula"

NEEDS_EULA = (
    "Setup downloads Mojang's bedrock-samples pack, which the Minecraft EULA covers. "
    f"Read {EULA} and run setup again accepting it."
)

Progress = Callable[[str, str], None]


class SetupError(Exception):
    pass


# ---- what is built

def fingerprint() -> str:
    """Changes when the pin, a patch or the engine's source changes."""
    digest = hashlib.sha256(CINNABAR_COMMIT.encode())
    for path in [*patches(), *engine_files(ENGINE_SOURCE)]:
        digest.update(path.name.encode() + b"\0" + _unix(path.read_bytes()) + b"\0")
    return digest.hexdigest()


def _unix(data: bytes) -> bytes:
    return data.replace(b"\r\n", b"\n")


def patches() -> list[Path]:
    return sorted(PATCHES.glob("*.patch"))


def engine_files(root: Path) -> list[Path]:
    return sorted(p for p in root.rglob("*") if p.is_file() and "target" not in p.relative_to(root).parts)


def read_state(cache: Cache) -> dict:
    for attempt in range(50):
        try:
            return json.loads(cache.state.read_text(encoding="utf-8"))
        except FileNotFoundError:
            # Windows: also seen for a moment while the file is being replaced
            if attempt == 10 or not cache.home.exists():
                break
        except (PermissionError, ValueError):
            pass
        time.sleep(0.02)
    return {"state": "never run"}


def running(cache: Cache) -> bool:
    state = read_state(cache)
    return state["state"] == "running" and time.time() - state["beat"] < HEARTBEAT_SECONDS * 10


def missing(cache: Cache) -> str | None:
    """Why the engine cannot be used, or None."""
    if cache.binary.exists() and cache.vanilla_ui.exists():
        if read_state(cache).get("built") == fingerprint():
            return None
        return "The engine is older than this version of the repo. Run setup again."
    if running(cache):
        return "Setup is still running. Call setup again to see how far it is."
    return "The engine is not built yet. Run setup first."


# ---- steps

def _need(tool: str, hint: str) -> None:
    if shutil.which(tool) is None:
        raise SetupError(f"{tool} was not found on PATH. {hint}")


def check_tools() -> None:
    _need("git", "Install it from https://git-scm.com.")
    _need("cargo", "Install Rust with rustup from https://rustup.rs (on Windows also its Visual Studio C++ build tools).")


class Runner:
    """Runs a step's commands, writing their output to the log and reporting each line."""

    def __init__(self, log, progress: Progress):
        self.log, self.progress = log, progress

    def __call__(self, args: list, what: str, cwd: Path | None = None, env: dict | None = None,
                 on_line: Callable[[str], None] = lambda _: None) -> None:
        self.log.write(f"\n$ {' '.join(map(str, args))}\n")
        child = subprocess.Popen(
            list(map(str, args)), cwd=cwd, env={**os.environ, **(env or {})},
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace",
            **process.options(),
        )
        tail: deque[str] = deque(maxlen=25)
        for line in child.stdout:
            self.log.write(line)
            self.log.flush()
            tail.append(line)
            on_line(line.strip())
        if child.wait() != 0:
            raise SetupError(f"{what} failed (full log: {self.log.name}):\n{''.join(tail).strip()}")


def _git(checkout: Path, *args: str, data: bytes | None = None) -> subprocess.CompletedProcess:
    options = process.options()
    if data is not None:
        del options["stdin"]
    return subprocess.run(["git", "-C", str(checkout), *args], input=data, capture_output=True, **options)


def clone(cache: Cache, run: Runner) -> None:
    checkout = cache.checkout
    if _git(checkout, "rev-parse", "HEAD").stdout.decode().strip() == CINNABAR_COMMIT:
        return
    if not (checkout / ".git").exists():
        checkout.mkdir(parents=True, exist_ok=True)
        run(["git", "init", "-q", checkout], "git init")
        for key, value in {"core.autocrlf": "false", "core.longpaths": "true"}.items():
            run(["git", "-C", checkout, "config", key, value], "git config")
    run(["git", "-C", checkout, "fetch", "--depth", "1", CINNABAR_URL, CINNABAR_COMMIT], "Downloading Cinnabar")
    if _edits(checkout) and not _edits_are_ours(checkout):
        raise SetupError(_edited(checkout))
    run(["git", "-C", checkout, "checkout", "-q", "--force", "--detach", CINNABAR_COMMIT], "Checking out Cinnabar")


def _edits(checkout: Path) -> bytes:
    # cargo itself adds the engine crate to Cargo.lock
    return _git(checkout, "diff", "HEAD", "--no-ext-diff", "--", ".", ":!Cargo.lock").stdout


def _applied(checkout: Path) -> Path:
    return checkout / ".git" / "bedrock-ui-patches.json"


def _sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _edits_are_ours(checkout: Path) -> bool:
    try:
        return json.loads(_applied(checkout).read_text())["diff"] == _sha(_edits(checkout))
    except (OSError, ValueError, KeyError):
        return False


def _edited(checkout: Path) -> str:
    return (f"{checkout} has changes setup did not make. Save them as a patch, or build them as they are with "
            "--keep-edits, or drop them with: git reset --hard")


def apply_patches(checkout: Path, files: list[Path]) -> None:
    """Leaves the checkout as the pinned commit plus `files`, touching nothing when it already is."""
    want = _sha(b"\0".join(f.read_bytes() for f in files))
    edits = _edits(checkout)
    if edits and not _edits_are_ours(checkout):
        raise SetupError(_edited(checkout))
    if edits and json.loads(_applied(checkout).read_text())["patches"] == want:
        return
    _git(checkout, "reset", "-q", "--hard", "HEAD")
    for file in files:
        done = _git(checkout, "apply", "--index", "--whitespace=nowarn", "-", data=file.read_bytes())
        if done.returncode != 0:
            _git(checkout, "reset", "-q", "--hard", "HEAD")
            raise SetupError(f"Patch {file.name} does not fit Cinnabar {CINNABAR_COMMIT[:10]}:\n{done.stderr.decode().strip()}")
    _applied(checkout).write_text(json.dumps({"patches": want, "diff": _sha(_edits(checkout))}))


def copy_engine(source: Path, target: Path) -> None:
    """Mirrors the crate, writing only changed files so cargo rebuilds only those."""
    wanted = {p.relative_to(source): _unix(p.read_bytes()) for p in engine_files(source)}
    for old in engine_files(target) if target.exists() else []:
        if old.relative_to(target) not in wanted:
            old.unlink()
    for relative, data in wanted.items():
        path = target / relative
        if not path.exists() or path.read_bytes() != data:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)


def build(cache: Cache, run: Runner, jobs: int | None, test: bool = False) -> None:
    seen = 0

    def on_line(line: str) -> None:
        nonlocal seen
        if line.startswith("Compiling "):
            seen += 1
            run.progress("build", f"{seen} crates so far, now {line.split()[1]}")

    crates = ["-p", "asset-compiler", "--bin", "assetc", "-p", "bedrock-ui-engine", "--bin", "bedrock-ui-engine"]
    limit = ["-j", str(jobs)] if jobs else []
    # line tables only help debugging the engine, and cost gigabytes
    env = {"CARGO_TARGET_DIR": str(cache.build), "CARGO_BUILD_BUILD_DIR": str(cache.build),
           "CARGO_PROFILE_DEV_DEBUG": "0", "CARGO_INCREMENTAL": "0", "CARGO_TERM_COLOR": "never"}
    run(["cargo", "build", *crates, *limit], "Building the engine", cwd=cache.checkout, env=env, on_line=on_line)
    if test:
        run.progress("build", "the engine's own tests")
        run(["cargo", "test", "-p", "bedrock-ui-engine", *limit], "The engine's tests", cwd=cache.checkout, env=env,
            on_line=lambda line: run.progress("build", line) if line.startswith("test ") else None)
    install(cache.build / "debug" / exe("bedrock-ui-engine"), cache.binary)


def install(built: Path, binary: Path) -> None:
    """Replaces the engine even while the old one runs: Windows lets it be renamed, not overwritten."""
    binary.parent.mkdir(parents=True, exist_ok=True)
    for old in binary.parent.glob("*.old"):
        try:
            old.unlink()
        except PermissionError:
            pass  # still running
    if binary.exists():
        os.replace(binary, binary.with_name(f"{binary.name}.{time.time_ns()}.old"))
    shutil.copy2(built, binary)


def fetch_assets(cache: Cache, run: Runner) -> None:
    assetc = cache.build / "debug" / exe("assetc")
    run([assetc, "prepare", "--accept-eula", "--only", CARRIERS], "Preparing the vanilla assets", cwd=cache.checkout,
        on_line=lambda line: run.progress("assets", line))


# ---- the whole run

@contextmanager
def _state(cache: Cache) -> Iterator[dict]:
    """Keeps setup.json current while a setup runs, so another process can follow it."""
    state = {"state": "running", "step": "", "detail": "", "built": read_state(cache).get("built")}
    stop = Event()

    def save() -> None:
        state["beat"] = time.time()
        partial = cache.state.with_suffix(".tmp")
        partial.write_text(json.dumps(state), encoding="utf-8")
        try:
            os.replace(partial, cache.state)
        except PermissionError:
            pass  # Windows: someone is reading it; the next beat writes it

    def beat() -> None:
        while not stop.wait(HEARTBEAT_SECONDS):
            save()

    save()
    thread = Thread(target=beat, daemon=True)
    thread.start()
    try:
        yield state
        state.update(state="done", detail="")
    except BaseException as error:
        state.update(state="failed", detail=str(error) or type(error).__name__)
        raise
    finally:
        stop.set()
        thread.join()
        save()


def run(cache: Cache, accept_eula: bool, jobs: int | None = None, keep_edits: bool = False,
        test: bool = False, progress: Progress = lambda step, detail: None) -> None:
    """Does every step that is not done yet. Safe to repeat."""
    if not ENGINE_SOURCE.is_dir():
        raise SetupError(f"{ENGINE_SOURCE} is missing: run from a clone of the repo, not an installed wheel.")
    if not accept_eula and not cache.vanilla_ui.exists():
        raise SetupError(NEEDS_EULA)
    if running(cache):
        raise SetupError("Another setup is running for this cache directory.")
    cache.home.mkdir(parents=True, exist_ok=True)
    with _state(cache) as state, open(cache.log, "w", encoding="utf-8") as log:
        def report(step: str, detail: str) -> None:
            state.update(step=step, detail=detail)
            progress(step, detail)

        runner = Runner(log, report)
        report("tools", "checking git and cargo")
        check_tools()
        report("clone", f"Cinnabar {CINNABAR_COMMIT[:10]}")
        clone(cache, runner)
        report("patch", f"{len(patches())} patches and the engine crate")
        if not keep_edits:
            apply_patches(cache.checkout, patches())
        copy_engine(ENGINE_SOURCE, cache.engine_copy)
        built = fingerprint()
        report("build", "the first build takes a while")
        build(cache, runner, jobs, test)
        report("assets", "vanilla UI, language and fonts")
        fetch_assets(cache, runner)
        state["built"] = built


def start(cache: Cache, jobs: int | None) -> None:
    """Runs setup in its own process, which outlives the MCP client's timeout. Returns once it reports."""
    asked = time.time()
    args = [sys.executable, "-m", "bedrock_ui_mcp", "setup", "--accept-eula", *(["--jobs", str(jobs)] if jobs else [])]
    process.start_detached(args, cwd=REPO, env={**os.environ, "BEDROCK_UI_HOME": str(cache.home)})
    while read_state(cache).get("beat", 0) < asked:
        if time.time() > asked + 30:
            raise SetupError(f"Setup did not start. Try it in a terminal: {' '.join(args)}")
        time.sleep(0.2)


def describe(state: dict) -> str:
    if state["state"] == "running":
        step = state["step"]
        place = f"{STEPS.index(step) + 1}/{len(STEPS)} {step}" if step in STEPS else "starting"
        return f"setup is running: {place}: {state['detail']}"
    if state["state"] == "failed":
        return f"setup failed at {state['step']}: {state['detail']}"
    return "setup is done" if state["state"] == "done" else "setup has not run"
