"""How engine.py talks to the engine, with a stand-in for it."""

import sys

import pytest

from bedrock_ui_mcp import engine


@pytest.fixture
def fake(tmp_path, monkeypatch):
    def install(code):
        script = tmp_path / "fake.py"
        script.write_text("import json, sys\n" + code)
        monkeypatch.setattr(engine, "_command", lambda: [sys.executable, str(script)])
    return install


def test_passes_arguments_and_reads_lines(fake, tmp_path):
    fake("print('noise'); print(json.dumps({'args': sys.argv[1:]}))")
    seen = []
    lines = engine.render(["f.json"], ["low", "high.mcpack"], tmp_path, ["pc-4k"], "-a", ["x*"], on_line=seen.append)
    assert lines == seen == [{"args": ["render", "--pack", "low", "--pack", "high.mcpack", "--rules", "-a", "--out",
                                       str(tmp_path), "--form", "f.json", "--size", "pc-4k", "--only", "x*"]}]


def test_reports_the_engines_own_error(fake):
    fake("print(json.dumps({'error': 'pack x: not found'})); sys.exit(1)")
    with pytest.raises(engine.EngineError, match="^pack x: not found$"):
        engine.run(["render"])


def test_a_crash_shows_the_last_output(fake):
    fake("sys.stderr.write('line\\n' * 100000 + 'panicked at here\\n'); sys.exit(101)")
    with pytest.raises(engine.EngineError, match="code 101(.|\n)*panicked at here"):
        engine.run(["render"])
