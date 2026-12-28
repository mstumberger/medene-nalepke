# Contributing

Bug reports and pull requests are welcome. The program UI, the code comments and the user
guide are in Slovenian; issues may be written in Slovenian or English.

Before a pull request:

```
RUSTFLAGS="-D warnings" cargo test
```

Tests must not use the network, a real printer or your own data folder. Use generic sample
data only: no real names, addresses or phone numbers in code, tests, designs or screenshots.

## Command line, for checking the rendering

```
medene-nalepke izrisi klasicna-okrogla-60 nalepka.png
medene-nalepke izrisi klasicna-okrogla-60 pola.pdf --pola
medene-nalepke mesano L7104REV mesano.pdf klasicna-okrogla-60 - moja-okrogla.toml
medene-nalepke test testna-stran.pdf
```

The commands use sample content. The window also accepts `--mapa <settings folder>`.

## Design files

A design is a TOML file: name, description, shape (`[shape]`: `round`, `rect`, `ellipse`,
`amphora`, `jar`) and a list of layers (`[[element]]`, bottom to top). Element types: `background`,
`field`, `dots`, `honeycomb`, `inner_line`, `cut_outline`, `traces`, `bees`, `bee_outline`,
`logo`, `text`, `image`, `rect_shape`, `ellipse_shape`, `line_shape`, `path`, `barcode`.
Units are millimetres from the label centre; on the amphora `x` runs along the arc from the
middle and `y` is the depth from the top edge. Built-in designs are in `templates/`.
The `jar` shape (a label for a jar that widens towards the bottom) has `width` at the bottom corners,
`height` without the bump, `top_sag` and `bottom_sag` (how far the middle of each edge is below its ends),
`corner_r`, `bump_r` (radius of the round bump at the top, 0 = none) and `bleed`; its origin is the centre of
the box without the bump.

## How it works

`eframe/egui` for the interface, an own SVG renderer in millimetres, `resvg` for preview and
printing, `svg2pdf` for PDF. Text (also on an arc) is laid out by the program itself:
`rustybuzz` shapes it, `ttf-parser` gives the glyph outlines.
