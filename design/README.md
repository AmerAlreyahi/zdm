# ZDM design

131 screens in 12 groups. Draft: liked, not every screen approved.
Two themes of its own, Iris (dark) and Mist (light), and seven more.

`fonts/` holds the fonts for the pictures (OFL). `source/` makes every board. From there: `python3 build.py && python3 measure.py && python3 build.py`, then
`bash shot.sh <board>...` for pictures and `python3 sheets.py` for one overview per page.
`source/zdm.css` is the stylesheet. `canvas/` and `shots/` are output.
`python3 book.py` puts every screen in `review/` (needs the pictures first).
Themes live in `source/themes.py`: it checks contrast, and `themes.css()` makes the block between `/*THEMES*/` and `/*END*/` in `zdm.css`.
