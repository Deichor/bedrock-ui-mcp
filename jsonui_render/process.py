"""Child process options: never our stdin (it carries MCP), no console window, low priority."""

import os
import subprocess
import sys


def options(low_priority: bool = True) -> dict:
    if sys.platform == "win32":
        flags = subprocess.CREATE_NO_WINDOW
        if low_priority:
            flags |= subprocess.BELOW_NORMAL_PRIORITY_CLASS
        return {"stdin": subprocess.DEVNULL, "creationflags": flags}
    extra = {"preexec_fn": lambda: os.nice(10)} if low_priority else {}
    return {"stdin": subprocess.DEVNULL, **extra}
