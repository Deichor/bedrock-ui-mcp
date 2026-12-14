# Patches to Cinnabar

These patches change [Cinnabar](https://github.com/cinnabar-mc/cinnabar), which is licensed under the
PolyForm Noncommercial License 1.0.0: <https://polyformproject.org/licenses/noncommercial/1.0.0>.

This repo does not contain Cinnabar. Setup downloads it from its own repository, at commit
`a42e057e1c47bd1e115bcf8883f6e514ce2cb3f7`, and applies the patches to that copy on your machine. The few
lines of Cinnabar's code shown as context in a patch, the patched copy and the engine built from it are
all under Cinnabar's license, so they may be used for noncommercial purposes only.

They are applied in name order:

| Patch | Why |
|---|---|
| `0001-add-engine-crate` | Cargo builds our `engine/` as part of Cinnabar's workspace |
| `0002-form-report-access` | lets the report read missing textures and control counts, and a picture wait for its textures |
| `0003-more-server-texture-pages` | packs with many large textures drew some of them blurry or not at all |
| `0004-smooth-label-lines` | hook for the `smooth-line-pitch` rule |
| `0005-exact-texels` | a texture drawn at half its size changed with its place on the atlas page, so a form's picture changed with the forms drawn before it |
| `0010-latch-toggles` | a toggle bound `once` forgot its tap on the next frame, so menus that show a press with one never did |
| `0011-form-interaction-access` | lets `interact` decide when a press answers and read the form's animations |
| `0012-touch-forms` | builds a pack's touch branches on phone screens, where lists scroll by dragging |
