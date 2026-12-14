# How close it is

Compared with 4K screenshots of one custom form with a smooth font (December 2026), with the rules on:
panels and rows have the same size, text is within 1 % of its size and 1 px of its height on the screen,
and sits about 5 px (under 1 GUI px) further right. That is one screen; others may differ.

Known gaps:

- Minecraft's own bitmap font is not drawn; Cinnabar's look-alike is. Widths can differ a little.
- Real phones use their own GUI scale and design size. `android` and `iphone` have the right pixels but
  follow the desktop rule.
- The world, blur and menu behind a form are a flat colour.
- A missing texture is white here and magenta and black in the game, except where a rule says so.
- Smooth font pages are drawn for an MSDF distance range of 2 px, since the files do not say theirs.
- Sliders, dropdowns and text boxes answer the pointer as Cinnabar has it; that was not compared with the game.
- Sounds are named, not played. The phone keyboard is not shown.
- Only server forms are drawn, not the HUD, chests or other screens.
- `render_control` puts a control outside its parent, so data from a collection is missing.

When the game and this tool disagree, the game is right.

The same form and packs give the same picture every time, whatever was drawn before. The example forms come
out byte for byte the same on Windows 11 and Ubuntu 24.04. macOS was not tried.
