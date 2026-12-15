#!/usr/bin/env python3
"""Drawing kit for this submission's figures.

The subject of this design is a message that carries its own itinerary, so the
figures are drawn the way a transit network is drawn. A service is a stop. A
checkout is a journey through stops in an order that the ticket, not the
network, decides. Reading a figure here means following one line from one end
to the other, which is also the only way to read the running system.

Four marks, four meanings:

  a stop        a service that the slip visits, numbered in visiting order
  an interchange a stop that owes something back if the journey later fails:
                drawn as a ring around the stop, because this is where a
                return journey can begin
  the line      the forward route, in tangerine, always left to right
  the return    the unwinding route, in teal, always right to left and always
                drawn below the line, because it retraces stops already made

Shapes are chamfered at the top-left corner, the way a ticket is clipped.
Nothing is rounded, nothing has a shadow, and no figure uses red: an unwound
checkout is a planned outcome of this design, not a fault.

Everything is drawn at a design width of 880 units.
"""
from pathlib import Path

OUT = Path(__file__).parent / "src"

# Futura for prose and for the network's own labels; Andale Mono for anything
# quoted out of the system: a field name, an operation, a SKU, an identifier.
FONT = "Futura, 'Futura PT', 'Century Gothic', 'Trebuchet MS', sans-serif"
MONO = "'Andale Mono', 'PT Mono', Consolas, 'Courier New', monospace"

INK = "#232021"       # text, and the outline of anything MaltaShop runs
QUIET = "#6b6360"     # secondary text
RULE = "#c9c2bd"      # structure that carries no meaning of its own
LINE = "#c8551b"      # the forward route. A slip travelling onward.
BACK = "#1e5f63"      # the return route. A slip unwinding. Nothing else.
PAPER = "#f3efe9"     # one fill, for something outside MaltaShop's control
WHITE = "#ffffff"

COLOURS = {"ink": INK, "quiet": QUIET, "line": LINE, "back": BACK}

TRACK, STEM, HAIR = 5.0, 1.7, 1.0
LOOSE = "7 4"         # asynchronous: nobody is waiting
SKETCH = "2 4"        # planned, not built


def svg(width, height, body):
    heads = "".join(
        f'<marker id="h-{name}" viewBox="0 0 10 10" refX="8.6" refY="5" markerWidth="4.6" '
        f'markerHeight="4.6" orient="auto-start-reverse">'
        f'<path d="M0,1 L9.4,5 L0,9 z" fill="{colour}"/></marker>'
        for name, colour in COLOURS.items())
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
            f'viewBox="0 0 {width} {height}" font-family="{FONT}">\n<defs>{heads}</defs>\n'
            f'<rect width="{width}" height="{height}" fill="white"/>\n{body}\n</svg>\n')


def esc(value):
    return str(value).replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def label(x, y, content, size=12, anchor="middle", colour=INK, weight=None, italic=False,
          caps=False, track=None, mono=False):
    body = str(content).upper() if caps else content
    spacing = track if track is not None else (1.6 if caps else None)
    attrs = f' font-weight="{weight}"' if weight else ""
    attrs += ' font-style="italic"' if italic else ""
    attrs += f' letter-spacing="{spacing}"' if spacing else ""
    attrs += f' font-family="{MONO}"' if mono else ""
    return (f'<text x="{x}" y="{y}" font-size="{size}" text-anchor="{anchor}" fill="{colour}"'
            f'{attrs}>{esc(body)}</text>')


def stack(x, y, rows, size=10, gap=13, **kw):
    return "\n".join(label(x, y + i * gap, row, size=size, **kw) for i, row in enumerate(rows))


def hair(x1, y1, x2, y2, colour=RULE, width=HAIR, pattern=None):
    dash = f' stroke-dasharray="{pattern}"' if pattern else ""
    return (f'<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="{colour}" '
            f'stroke-width="{width}"{dash}/>')


def clip(x, y, w, h, fill=WHITE, stroke=INK, width=HAIR, cut=11):
    """A chamfered box: the top-left corner is clipped, the way a ticket is."""
    d = (f"M {x + cut},{y} L {x + w},{y} L {x + w},{y + h} L {x},{y + h} "
         f"L {x},{y + cut} Z")
    return (f'<path d="{d}" fill="{fill}" stroke="{stroke}" stroke-width="{width}" '
            f'stroke-linejoin="miter"/>')


def service(x, y, w, h, name, rows=(), stroke=INK, fill=WHITE, size=12.5, foot=None,
            width=HAIR):
    """A service: something that runs, is released on its own, and can be a stop."""
    parts = [clip(x, y, w, h, fill=fill, stroke=stroke, width=width),
             label(x + w / 2, y + 23, name, size=size, weight="600", colour=stroke)]
    if rows:
        parts.append(stack(x + w / 2, y + 41, rows, colour=QUIET, mono=True, size=9.5))
    if foot:
        parts.append(label(x + w / 2, y + h - 10, foot, size=9, colour=QUIET, italic=True))
    return "\n".join(parts)


def store(x, y, w, h, name, rows=(), stroke=INK, fill=WHITE, size=11.5):
    """State that outlives a request. The ruled band across the head is the motif."""
    parts = [clip(x, y, w, h, fill=fill, stroke=stroke),
             hair(x, y + 25, x + w, y + 25, stroke, HAIR),
             label(x + w / 2, y + 18, name, size=size, weight="600", colour=stroke)]
    if rows:
        parts.append(stack(x + w / 2, y + 42, rows, colour=QUIET, mono=True, size=9))
    return "\n".join(parts)


def track(points, colour="line", width=TRACK, pattern=None, head=True):
    """A route: straight runs joined at right angles, like a network diagram."""
    dash = f' stroke-dasharray="{pattern}"' if pattern else ""
    cap = f' marker-end="url(#h-{colour})"' if head else ""
    d = "M " + " L ".join(f"{x},{y}" for x, y in points)
    return (f'<path d="{d}" fill="none" stroke="{COLOURS[colour]}" stroke-width="{width}"'
            f'{dash}{cap} stroke-linejoin="round" stroke-linecap="butt"/>')


def wire(x1, y1, x2, y2, colour="ink", width=HAIR, pattern=None, head=True):
    """An ordinary call or message, not part of a route."""
    dash = f' stroke-dasharray="{pattern}"' if pattern else ""
    cap = f' marker-end="url(#h-{colour})"' if head else ""
    return (f'<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="{COLOURS[colour]}" '
            f'stroke-width="{width}"{dash}{cap}/>')


def stop(x, y, number, name=None, under=None, ring=False, colour=LINE, radius=13):
    """A stop on the route. A ring marks an interchange: a stop that owes an undo."""
    parts = []
    if ring:
        parts.append(f'<circle cx="{x}" cy="{y}" r="{radius + 5}" fill="{WHITE}" '
                     f'stroke="{BACK}" stroke-width="{STEM}"/>')
    parts.append(f'<circle cx="{x}" cy="{y}" r="{radius}" fill="{colour}" stroke="{WHITE}" '
                 f'stroke-width="{HAIR}"/>')
    parts.append(label(x, y + 4.5, number, size=12.5, colour=WHITE, weight="600"))
    # The offsets do not depend on the ring, so a row of stops reads as a row
    # whether or not a particular stop owes an undo.
    if name:
        parts.append(label(x, y - radius - 22, name, size=11, colour=INK, weight="600"))
    if under:
        parts.append(label(x, y + radius + 28, under, size=9, colour=QUIET, mono=True))
    return "\n".join(parts)


def terminus(x, y, name, colour=INK, radius=7):
    """Where a journey starts or ends. Hollow, so it reads as an end and not a stop."""
    return "\n".join([
        f'<circle cx="{x}" cy="{y}" r="{radius}" fill="{WHITE}" stroke="{colour}" '
        f'stroke-width="{STEM}"/>',
        label(x, y - radius - 11, name, size=10, colour=colour, caps=True, weight="600"),
    ])


def tag(x, y, text, colour=LINE, mono=True, anchor="middle"):
    """A clipped ticket carrying one short machine-readable string."""
    w = len(text) * (5.9 if mono else 6.3) + 16
    left = x - w / 2 if anchor == "middle" else x
    return "\n".join([
        clip(left, y - 9, w, 17, fill=WHITE, stroke=colour, width=HAIR, cut=5),
        label(left + w / 2, y + 3.5, text, size=9, colour=colour, mono=mono),
    ])


def card(x, y, w, h, heading, rows, key_x=16, value_x=None, stroke=INK, top=23, gap=15,
         size=9.5):
    """The slip itself, or any other document: left-aligned rows under a heading."""
    parts = [clip(x, y, w, h, fill=WHITE, stroke=stroke)]
    if heading:
        parts.append(label(x + key_x, y + top, heading, size=11.5, anchor="start",
                           weight="600", colour=stroke, caps=True))
        parts.append(hair(x + key_x, y + top + 7, x + w - key_x, y + top + 7, RULE, HAIR))
    start = y + top + (24 if heading else 0)
    for i, row in enumerate(rows):
        key, meaning = row if isinstance(row, tuple) else (row, None)
        yy = start + i * gap
        parts.append(label(x + key_x, yy, key, size=size, anchor="start", colour=INK,
                           mono=True))
        if meaning:
            parts.append(label(x + (value_x or w * 0.42), yy, meaning, size=size,
                               anchor="start", colour=QUIET))
    return "\n".join(parts)


def region(x, y, w, h, name, colour=QUIET):
    """A boundary: who owns what. Named on a clipped plate at the top-left."""
    plate = len(name) * 6.2 + 20
    return "\n".join([
        f'<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="none" stroke="{colour}" '
        f'stroke-width="{HAIR}" stroke-dasharray="1 3"/>',
        clip(x, y - 17, plate, 17, fill=colour, stroke=colour, cut=5),
        label(x + plate / 2, y - 5, name, size=8.5, colour=WHITE, caps=True, weight="600"),
    ])


def tally(x, y, value, name, colour=INK):
    """One number that matters, with its unit set beneath it."""
    return "\n".join([
        label(x, y, value, size=21, colour=colour, weight="600", anchor="start"),
        label(x, y + 14, name, size=8.5, colour=QUIET, anchor="start", caps=True),
    ])


def head(width, number, heading, standfirst=None):
    """Figure number on a tangerine plate, heading beside it, over a single rule."""
    plate = 78
    parts = [clip(44, 20, plate, 19, fill=LINE, stroke=LINE, cut=6),
             label(44 + plate / 2, 33.5, f"FIG {number}", size=10, colour=WHITE,
                   weight="600", caps=True, track=1.3),
             label(44, 62, heading, size=15.5, anchor="start", colour=INK, weight="600")]
    y = 62
    if standfirst:
        y += 18
        parts.append(label(44, y, standfirst, size=10.5, anchor="start", colour=QUIET,
                           italic=True))
    parts.append(hair(44, y + 13, width - 44, y + 13, RULE, STEM))
    return "\n".join(parts)


def key(x, y, entries, gap=16):
    """A key to the lines. Each entry is (colour, pattern-or-None, wording)."""
    parts = []
    for i, (colour, pattern, wording) in enumerate(entries):
        yy = y + i * gap
        parts.append(hair(x, yy - 3.5, x + 26, yy - 3.5, colour, 4.0, pattern))
        parts.append(label(x + 34, yy, wording, size=9.5, anchor="start", colour=QUIET))
    return "\n".join(parts)


def aside(x, y, rows, anchor="start", colour=QUIET):
    return stack(x, y, rows, size=9.5, gap=13, anchor=anchor, colour=colour, italic=True)


def write(name, markup):
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / f"{name}.svg").write_text(markup, encoding="utf-8")
    print(f"  wrote src/{name}.svg")
