# Retail rules

The real client does some things Cinnabar does not. Each one we know is a rule in
[`engine/src/rules`](../engine/src/rules/mod.rs) with the evidence for it. They are on by default, except where
the table says so. Every tool
that draws takes `rules`: `all`, `none`, a list to use (`a,b`) or a list to leave out (`-a,-b`).

| Rule | What the game does |
|---|---|
| `read-minus-read-texture` | a `#texture` binding like `(('%.9s' * #x) - ('%.4s' * #x))` draws the missing texture |
| `smooth-font-size` | size and position of a pack's smooth font glyphs |
| `smooth-line-pitch` | distance between the lines of `font_type: "smooth"` labels |
| `answer-on-press` | a button answers when the mouse goes down, not when it comes up |
| `exit-hold` | a form stays drawn until its `screen.exit_pop` animation ends, and goes at once without one |
| `exit-blocks-input` (assumed) | a form takes no input while it leaves |
| `pressed-face-stays` (assumed) | a plain button keeps its pressed look while the form leaves |
| `next-form-waits` (assumed) | the next form opens when the last one is gone |
| `touch-answers-on-press` (assumed, off) | a finger answers when it lands; add it with `all,touch-answers-on-press` |

Assumed means nobody has checked it in the game. Switch such a rule off to see the other possibility.

To add one: add a `Rule` in `engine/src/rules/mod.rs` saying what the game does and how you know (best: a
screenshot compared with the render), list it in `ALL`, check `rules.on(&YOUR_RULE)` where it applies, add
a test, and run setup again. If it needs a hook inside Cinnabar, add a patch to `patches/` and a row to its
[NOTICE](../patches/NOTICE.md).
