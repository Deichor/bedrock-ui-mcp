"""The tools through a real MCP client session, on the example pack. Skipped until setup was run."""

import base64
import io
import json
import os
import random
import shutil
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

import anyio
import pytest
from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client
from PIL import Image

from bedrock_ui_mcp import paths, setup

pytestmark = pytest.mark.skipif(setup.missing(paths.cache()) is not None, reason="the engine is not built")

PACK = paths.REPO / "examples" / "pack"
FORMS = paths.REPO / "examples" / "forms"
PLANK = (205, 168, 112)


def call(tool, **arguments):
    """The tool's result as (is_error, [text or picture, ...])."""
    async def session():
        # the client passes on only a few variables by itself, and not BEDROCK_UI_HOME
        server = StdioServerParameters(command=sys.executable, args=["-m", "bedrock_ui_mcp", "serve"], cwd=paths.REPO,
                                       env=dict(os.environ))
        async with stdio_client(server) as (read, write), ClientSession(read, write) as client:
            await client.initialize()
            return (await client.call_tool(tool, arguments)).model_dump(by_alias=True)

    result = anyio.run(session)
    parts = [Image.open(io.BytesIO(base64.b64decode(c["data"]))) if c["type"] == "image" else c["text"]
             for c in result["content"]]
    return result["isError"], parts


def ok(tool, **arguments):
    failed, parts = call(tool, **arguments)
    assert not failed, parts
    return parts


@pytest.fixture
def broken_pack(tmp_path):
    """The example pack as a .mcpack: one texture gone, one icon read minus a read, one unlisted file."""
    folder = tmp_path / "pack"
    shutil.copytree(PACK, folder)
    (folder / "textures/ui/harbor/board.png").unlink()
    ui = folder / "ui/server_form.json"
    plain = '"binding_name": "#form_button_texture", "binding_name_override": "#texture", "binding_type": "collection", "binding_collection_name": "form_buttons"'
    text = ui.read_text(encoding="utf-8")
    assert plain in text
    read = plain.replace("#form_button_texture", "#form_button_text").replace('"#texture"', '"#form_button_text"')
    icon = "(('%.9s' * #form_button_text) - ('%.4s' * #form_button_text))"
    view = f'"binding_type": "view", "source_property_name": "{icon}", "target_property_name": "#texture"'
    ui.write_text(text.replace(plain, f"{read}}}, {{{view}"), encoding="utf-8")
    (folder / "ui/orphan.json").write_text('{"namespace": "orphan", "x": {"type": "panel"}}', encoding="utf-8")
    return shutil.move(shutil.make_archive(str(tmp_path / "broken"), "zip", folder), tmp_path / "broken.mcpack")


def test_setup_says_ready():
    assert ok("setup")[0].startswith("ready: ")


def test_render_form_returns_the_picture_and_a_report(tmp_path):
    picture, report = ok("render_form", form=str(FORMS / "harbor.json"), packs=[str(PACK)], out=str(tmp_path))
    report = json.loads(report)
    assert report["screen"]["gui_size"] == [480, 270]
    assert [t["text"] for t in report["texts"]] == ["Old Harbor", "Set sail", "Trade with the crew", "Rest at the inn"]
    assert [(t["index"], t["id"], t["label"]) for t in report["tappable"]] == [
        (0, "sail", "Set sail"), (1, "trade", "Trade with the crew"), (2, "rest", "Rest at the inn")]
    assert report["textures"]["missing"] == [] and report["pack_notes"] == []
    full = Image.open(report["png"]).convert("RGB")
    assert full.size == (1920, 1080) and picture.width <= 1568
    x, y, w, h = (v * 4 for v in report["tappable"][0]["box"])
    assert full.getpixel((int(x + w - 20), int(y + h / 2))) == PLANK


def test_every_form_kind_draws_from_inline_json(tmp_path):
    for name, text in {"leave": "Stay", "ship-log": "Flag"}.items():
        form = json.loads((FORMS / f"{name}.json").read_text(encoding="utf-8"))
        _, report = ok("render_form", form=form, packs=[], size="android", out=str(tmp_path / name))
        assert text in [t["text"] for t in json.loads(report)["texts"]]


def test_a_pack_with_problems_is_called_out(broken_pack, tmp_path):
    forms = tmp_path / "forms"
    shutil.copytree(FORMS, forms)
    (forms / "bad.json").write_text('{"type": "poster"}', encoding="utf-8")
    out = tmp_path / "out"
    summary = json.loads(ok("render_forms", forms=str(forms), packs=[str(broken_pack)], out=str(out),
                            sizes=["pc-1080p", "640x400"], only=["harbor", "bad"])[0])
    assert summary["drawn"] == 2 and (out / "640x400" / "harbor.png").exists()
    assert [(h["rule"], h["file"]) for h in summary["rule_hits"]] == [("read-minus-read-texture", "ui/server_form.json")]
    assert "orphan.json" in summary["pack_notes"][0]
    problems = {p["form"]: p for p in summary["problems"]}
    assert "want form, modal or custom_form" in problems["bad"]["error"]
    assert problems["pc-1080p/harbor"]["missing_textures"] == ["textures/ui/harbor/board"]


def test_a_form_does_not_go_on_with_the_animations_of_the_one_before(tmp_path):
    pack, forms, out = tmp_path / "pack", tmp_path / "forms", tmp_path / "out"
    shutil.copytree(PACK, pack)
    ui = pack / "ui/server_form.json"
    text, title = ui.read_text(encoding="utf-8"), '"offset": [0, 12],'
    assert title in text
    slide = '"slide": {"anim_type": "offset", "from": [0, 12], "to": [0, 120], "duration": 4},'
    text = text.replace(title, '"anims": ["@server_form.slide"],').replace('"long_form": {', f'{slide} "long_form": {{')
    ui.write_text(text, encoding="utf-8")
    forms.mkdir()
    for name in ("first", "second"):
        shutil.copy(FORMS / "harbor.json", forms / f"{name}.json")
    ok("render_forms", forms=str(forms), packs=[str(pack)], out=str(out))
    first, second = (json.loads((out / "pc-1080p" / f"{n}.json").read_text(encoding="utf-8"))["texts"][0]["box"]
                     for n in ("first", "second"))
    assert first == second and 40 < first[1] - 51 < 70


@pytest.fixture
def slow_image():
    """The URL of an 80x80 red picture that takes a moment to download."""
    body = io.BytesIO()
    Image.new("RGB", (80, 80), (200, 30, 30)).save(body, "PNG")

    class Server(BaseHTTPRequestHandler):
        def do_GET(self):
            time.sleep(0.7)
            self.send_response(200)
            self.end_headers()
            self.wfile.write(body.getvalue())

        def log_message(self, *_):
            pass

    server = HTTPServer(("127.0.0.1", 0), Server)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    yield f"http://127.0.0.1:{server.server_port}/face.png"
    server.shutdown()


def test_a_picture_does_not_depend_on_the_forms_before_it(slow_image, tmp_path):
    # The first form starts the download and the later ones have it at once, so their textures land on
    # other spots of the atlas. An icon drawn at half its size shows that: every pixel centre is on the
    # edge between two texels, and a rounding error picks the other one. Powers of two hide such errors.
    pack, forms, out = tmp_path / "pack", tmp_path / "forms", tmp_path / "out"
    shutil.copytree(PACK, pack)
    noise = random.Random(1).randbytes(136 * 136 * 3)
    Image.frombytes("RGB", (136, 136), noise).save(pack / "textures/ui/harbor/coin.png")
    ui = pack / "ui/server_form.json"
    text = ui.read_text(encoding="utf-8")
    assert '"size": [16, 16]' in text
    ui.write_text(text.replace('"size": [16, 16]', '"size": [17, 17]'), encoding="utf-8")
    form = json.loads((FORMS / "harbor.json").read_text(encoding="utf-8"))
    form["form"]["buttons"][0]["image"] = {"type": "url", "data": slow_image}
    forms.mkdir()
    for name in ("a", "b", "c"):
        (forms / f"{name}.json").write_text(json.dumps(form), encoding="utf-8")
    ok("render_forms", forms=str(forms), packs=[str(pack)], out=str(out), sizes=["pc-1080p", "android"])
    for size in ("pc-1080p", "android"):
        pictures = [Image.open(out / size / f"{name}.png").convert("RGB") for name in ("a", "b", "c")]
        for picture in pictures:
            assert (200, 30, 30) in {color for _, color in picture.getcolors(1 << 24)}
        assert pictures[0].tobytes() == pictures[1].tobytes() == pictures[2].tobytes()


def test_a_rule_can_be_switched_off(broken_pack, tmp_path):
    def icon(rules):
        _, report = ok("render_form", form=str(FORMS / "harbor.json"), packs=[str(broken_pack)], rules=rules,
                       out=str(tmp_path / rules))
        report = json.loads(report)
        x, y, _, h = report["tappable"][0]["box"]
        return Image.open(report["png"]).convert("RGB").getpixel((int((x + 10) * 4), int((y + h / 2 - 6) * 4)))

    assert icon("all") == (248, 0, 248)
    assert icon("-read-minus-read-texture") != (248, 0, 248)


def test_tap_sends_the_buttons_answer(tmp_path):
    picture, report = ok("interact", form=str(FORMS / "harbor.json"), packs=[str(PACK)], actions=["tap:trade"],
                         out=str(tmp_path))
    played = json.loads(report)["interaction"]
    assert played["error"] is None and played["final_answer"]["raw"] == "1\n"
    assert picture.size == (1568, 882)


def play(tmp_path, form, actions, **arguments):
    arguments.setdefault("packs", [str(PACK)])
    failed, parts = call("interact", form=str(FORMS / f"{form}.json"), actions=actions, out=str(tmp_path), **arguments)
    assert not failed, parts
    return json.loads(parts[1])["interaction"]


def test_the_mouse_answers_on_press_and_a_finger_on_release(tmp_path):
    assert play(tmp_path, "harbor", ["tap:trade"])["final_answer"]["at_ms"] == 0
    assert play(tmp_path, "harbor", ["tap:trade"], rules="-answer-on-press")["final_answer"]["at_ms"] == 80
    assert play(tmp_path, "harbor", ["tap:trade"], touch=True)["final_answer"]["at_ms"] == 80
    early = play(tmp_path, "harbor", ["tap:trade"], touch=True, rules="all,touch-answers-on-press")
    assert early["final_answer"]["at_ms"] == 0


def test_a_press_shows_while_the_form_leaves(tmp_path):
    press = [str(PACK), str(PACK.parent / "press-pack")]
    played = play(tmp_path, "harbor", ["tap:trade"], packs=press, frames_ms=[0, 100, 140, 160], animation=True)
    assert played["final_answer"]["form_stays_drawn_ms"] == 150
    assert [e["sound"] for e in played["events"] if "sound" in e] == ["random.click"]
    shots = {f["at_ms"]: Image.open(f["png"]).convert("RGB") for f in played["frames"]}
    edge, board = (1200, 492), (58, 74, 92)  # 2 GUI px below the row's top, where the board shows while it is down
    assert shots[0].getpixel(edge) == board
    assert shots[140].getpixel(edge) != board
    assert len(shots[160].getcolors()) == 1
    assert Image.open(played["animation"]).n_frames > 2


def test_a_custom_form_is_filled_in(tmp_path):
    played = play(tmp_path, "ship-log", ["tap:name", 'type:Heron "2"', "tap:lanterns", "drag:60,0@speed", "tap:flag",
                                         "wait:200", "tap:White", "scroll:20", "wait:400", "tap:Submit"])
    assert played["error"] is None
    assert json.loads(played["final_answer"]["raw"]) == [None, 'Heron "2"', False, 8, 2]


def test_a_flow_follows_the_answers(tmp_path):
    played = play(tmp_path, "harbor", ["tap:trade", "wait:600", "tap:1", "wait:600", "close"],
                  other_forms={"sure": str(FORMS / "leave.json")},
                  next_forms={"harbor": [{"answer": 1, "open": "sure"}], "sure": [{"answer": False, "open": "harbor"}]})
    assert [(a["form"], a["answer"]) for a in played["answers"]] == [("harbor", 1), ("sure", False), ("harbor", None)]
    assert played["final_answer"]["cancel_reason"] == "UserClosed" and played["open_at_end"] is None


def test_a_button_that_cannot_be_reached_is_an_error(tmp_path):
    assert "nothing to press" in play(tmp_path, "harbor", ["tap:Swim"])["error"]


def test_controls_are_listed_and_drawn_alone(tmp_path):
    listed = json.loads(ok("list_controls", packs=[str(PACK)], contains="harbor_button")[0])
    assert listed["controls"] == [{"name": "server_form.harbor_button", "type": "button", "base": "common.button"}]
    _, report = ok("render_control", control="server_form.harbor_face", packs=[str(PACK)], out=str(tmp_path),
                   size="800x400@1", props={"size": [200, 30], "$face": "textures/ui/harbor/plank"})
    picture = Image.open(json.loads(report)["png"]).convert("RGB")
    assert picture.getpixel((400, 200)) == PLANK
    assert picture.getpixel((400, 220)) != PLANK


def test_errors_reach_the_client():
    failed, parts = call("render_form", form=str(FORMS / "harbor.json"), packs=["no/such/pack.mcpack"])
    assert failed and "no/such/pack.mcpack" in parts[0]
    failed, parts = call("render_form", form=str(FORMS / "harbor.json"), packs=[], size="huge")
    assert failed and "WIDTHxHEIGHT" in parts[0]


def test_rules_are_listed():
    rules = json.loads(ok("list_rules")[0])
    assert all(rule["id"] and rule["what"] and rule["evidence"] for rule in rules)
