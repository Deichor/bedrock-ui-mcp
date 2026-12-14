"""The setup steps that need neither the network nor a build."""

import json
import os
import subprocess
import threading
import time

import pytest

from bedrock_ui_mcp import paths, setup


BASE = b"one\n" + b"-\n" * 9 + b"two\n"


def git(repo, *args):
    return subprocess.run(["git", "-C", str(repo), *args], check=True, capture_output=True, text=True).stdout


@pytest.fixture
def cache(tmp_path):
    return paths.Cache(tmp_path / "home")


@pytest.fixture
def repo(tmp_path):
    repo = tmp_path / "upstream"
    repo.mkdir()
    git(repo, "init", "-q")
    for key, value in {"user.name": "t", "user.email": "t@example.com", "core.autocrlf": "false"}.items():
        git(repo, "config", key, value)
    (repo / "a.txt").write_bytes(BASE)
    (repo / "Cargo.lock").write_bytes(b"lock\n")
    git(repo, "add", ".")
    git(repo, "commit", "-qm", "start")
    return repo


def patch(repo, tmp_path, name, old, new):
    """A patch file that replaces `old` with `new` in a.txt."""
    file = repo / "a.txt"
    before = file.read_bytes()
    file.write_bytes(before.replace(old, new))
    out = tmp_path / f"{name}.patch"
    out.write_bytes(git(repo, "diff").encode())
    file.write_bytes(before)
    return out


def test_patches_apply_once_and_follow_the_set(repo, tmp_path):
    one = patch(repo, tmp_path, "0001", b"one", b"ONE")
    two = patch(repo, tmp_path, "0002", b"two", b"TWO")
    setup.apply_patches(repo, [one])
    assert (repo / "a.txt").read_bytes() == BASE.replace(b"one", b"ONE")
    stamp = (repo / "a.txt").stat().st_mtime_ns
    setup.apply_patches(repo, [one])
    assert (repo / "a.txt").stat().st_mtime_ns == stamp
    setup.apply_patches(repo, [one, two])
    assert (repo / "a.txt").read_bytes() == BASE.replace(b"one", b"ONE").replace(b"two", b"TWO")
    setup.apply_patches(repo, [two])
    assert (repo / "a.txt").read_bytes() == BASE.replace(b"two", b"TWO")


def test_a_patch_may_add_a_file(repo, tmp_path):
    (repo / "new.txt").write_bytes(b"new\n")
    git(repo, "add", "new.txt")
    add = tmp_path / "0001.patch"
    add.write_bytes(git(repo, "diff", "--cached").encode())
    git(repo, "reset", "-q", "--hard")
    for files, there in ([add], True), ([add], True), ([], False):
        setup.apply_patches(repo, files)
        assert (repo / "new.txt").exists() == there


def test_a_patch_that_does_not_fit_is_named_and_undone(repo, tmp_path):
    good = patch(repo, tmp_path, "0001-good", b"one", b"ONE")
    bad = tmp_path / "0002-bad.patch"
    bad.write_bytes(good.read_bytes().replace(b" -\n", b" +\n"))
    with pytest.raises(setup.SetupError, match="0002-bad.patch does not fit"):
        setup.apply_patches(repo, [good, bad])
    assert git(repo, "status", "--short") == ""


def test_edits_setup_did_not_make_are_kept(repo, tmp_path):
    one = patch(repo, tmp_path, "0001", b"one", b"ONE")
    setup.apply_patches(repo, [one])
    (repo / "a.txt").write_bytes(b"mine\n")
    with pytest.raises(setup.SetupError, match="keep-edits"):
        setup.apply_patches(repo, [one])
    assert (repo / "a.txt").read_bytes() == b"mine\n"


def test_cargo_lock_changes_do_not_count_as_edits(repo, tmp_path):
    one = patch(repo, tmp_path, "0001", b"one", b"ONE")
    setup.apply_patches(repo, [one])
    (repo / "Cargo.lock").write_bytes(b"lock\nours\n")
    setup.apply_patches(repo, [one])
    assert (repo / "Cargo.lock").read_bytes() == b"lock\nours\n"


def test_the_engine_copy_mirrors_the_source(tmp_path):
    source, target = tmp_path / "engine", tmp_path / "copy"
    (source / "src").mkdir(parents=True)
    (source / "src" / "main.rs").write_bytes(b"fn main() {}\r\n")
    (source / "src" / "old.rs").write_bytes(b"")
    setup.copy_engine(source, target)
    main = target / "src" / "main.rs"
    assert main.read_bytes() == b"fn main() {}\n"
    stamp = main.stat().st_mtime_ns
    (source / "src" / "old.rs").unlink()
    setup.copy_engine(source, target)
    assert not (target / "src" / "old.rs").exists()
    assert main.stat().st_mtime_ns == stamp


def test_setup_asks_for_the_eula_before_anything_else(cache):
    with pytest.raises(setup.SetupError, match="minecraft.net/eula"):
        setup.run(cache, accept_eula=False)
    assert not cache.home.exists()


def test_a_missing_tool_is_named(cache, monkeypatch):
    monkeypatch.setattr(setup.shutil, "which", lambda tool: None if tool == "cargo" else tool)
    with pytest.raises(setup.SetupError, match="cargo was not found.*rustup"):
        setup.run(cache, accept_eula=True)
    state = setup.read_state(cache)
    assert state["state"] == "failed" and "cargo" in state["detail"]


def test_a_dead_setup_stops_counting_as_running(cache):
    cache.home.mkdir()
    cache.state.write_text(json.dumps({"state": "running", "step": "build", "detail": "", "beat": time.time()}))
    assert setup.running(cache)
    assert "still running" in setup.missing(cache)
    cache.state.write_text(json.dumps({"state": "running", "step": "build", "detail": "", "beat": time.time() - 60}))
    assert not setup.running(cache)
    assert "not built" in setup.missing(cache)


def test_the_state_can_be_read_while_it_is_written(cache):
    """A reader that takes a busy file for "never run" would start a second setup."""
    cache.home.mkdir()
    stop = threading.Event()

    def write():
        while not stop.is_set():
            partial = cache.state.with_suffix(".tmp")
            partial.write_text('{"state": "running"}')
            try:
                os.replace(partial, cache.state)
            except PermissionError:
                pass

    cache.state.write_text('{"state": "running"}')
    writer = threading.Thread(target=write)
    writer.start()
    try:
        assert {setup.read_state(cache)["state"] for _ in range(2000)} == {"running"}
    finally:
        stop.set()
        writer.join()


def test_an_engine_built_from_older_sources_is_refused(cache):
    for file in (cache.binary, cache.vanilla_ui):
        file.parent.mkdir(parents=True)
        file.touch()
    cache.state.write_text(json.dumps({"state": "done", "built": "something else"}))
    assert "Run setup again" in setup.missing(cache)
    cache.state.write_text(json.dumps({"state": "done", "built": setup.fingerprint()}))
    assert setup.missing(cache) is None
