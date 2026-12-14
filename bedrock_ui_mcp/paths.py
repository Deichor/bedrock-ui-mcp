"""Where things live: this repo's engine sources, and the cache the engine is built in."""

import os
import sys
from dataclasses import dataclass
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
ENGINE_SOURCE = REPO / "engine"
PATCHES = REPO / "patches"

CINNABAR_URL = "https://github.com/cinnabar-mc/cinnabar"
CINNABAR_COMMIT = "a42e057e1c47bd1e115bcf8883f6e514ce2cb3f7"


@dataclass(frozen=True)
class Cache:
    """The cache directory. `checkout` must stay: the engine reads the vanilla assets from it."""

    home: Path

    @property
    def checkout(self) -> Path:
        return self.home / "cinnabar"

    @property
    def engine_copy(self) -> Path:
        return self.checkout / "tools" / "bedrock-ui-engine"

    @property
    def build(self) -> Path:
        return self.home / "build"

    @property
    def binary(self) -> Path:
        return self.home / "bin" / exe("bedrock-ui-engine")

    @property
    def vanilla_ui(self) -> Path:
        return self.checkout / ".local" / "assets" / "compiled" / "vanilla-v1.mcbeui"

    @property
    def state(self) -> Path:
        return self.home / "setup.json"

    @property
    def log(self) -> Path:
        return self.home / "setup.log"


def exe(name: str) -> str:
    return name + (".exe" if sys.platform == "win32" else "")


def cache() -> Cache:
    home = os.environ.get("BEDROCK_UI_HOME")
    return Cache(Path(home).resolve() if home else Path.home() / ".cache" / "bedrock-ui")
