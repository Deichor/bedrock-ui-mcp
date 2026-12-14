"""Child process options: never our stdin (it carries MCP), no console window, low priority."""

import os
import subprocess
import sys


def start_detached(args: list[str], **extra) -> None:
    """Starts a process that keeps running when the MCP client ends this server and its children."""
    quiet = {"stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL, **options(), **extra}
    if sys.platform != "win32":
        subprocess.Popen(args, start_new_session=True, **quiet)
        return
    flags = quiet.pop("creationflags")
    try:
        subprocess.Popen(args, creationflags=flags | subprocess.CREATE_BREAKAWAY_FROM_JOB, **quiet)
    except PermissionError:  # the client's job does not let go of its processes
        subprocess.Popen(args, creationflags=flags, **quiet)


def options(low_priority: bool = True) -> dict:
    if sys.platform == "win32":
        flags = subprocess.CREATE_NO_WINDOW
        if low_priority:
            flags |= subprocess.BELOW_NORMAL_PRIORITY_CLASS
        return {"stdin": subprocess.DEVNULL, "creationflags": flags}
    extra = {"preexec_fn": lambda: os.nice(10)} if low_priority else {}
    return {"stdin": subprocess.DEVNULL, **extra}
