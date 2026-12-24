"""Draws the image of the releases of README.md: docs/images/roadmap-light.svg and roadmap-dark.svg.

At each release, change the states of STEPS, then run it from anywhere:

    python design/roadmap-image.py

docs/roadmap.md is the reference: this image says the same in a few words. The icons are drawn here, by LabCraft.
"""
import pathlib

IMAGES = pathlib.Path(__file__).resolve().parent.parent / "docs" / "images"

# Name, two lines, icon, state: done, now, next or later. One step is `now`.
STEPS = [
    ("0.6", "The bench has", "its panel", "gauge", "done"),
    ("0.7", "Several loops", "at once", "loop", "done"),
    ("0.8", "Drawing with", "the mouse", "mouse", "done"),
    ("0.9", "A clear IDE from", "the first minute", "window", "now"),
    ("0.10", "Your own", "libraries", "books", "next"),
    ("0.11", "An .exe for", "the operator", "box", "next"),
    ("Later", "The debugger", "", "bug", "later"),
]

# On a grid of 24.
ICONS = {
    "gauge": '<path d="M3 15a9 9 0 1 1 18 0M12 15l4-5"/>',
    "loop": '<path d="M4 12a8 8 0 0 1 14-5l2 2M20 4v5h-5M20 12a8 8 0 0 1-14 5l-2-2M4 20v-5h5"/>',
    "mouse": '<path d="M5 3l14 8-6 2-3 6z"/>',
    "window": '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9h18M9 9v11"/>',
    "books": '<path d="M4 4h4v16H4zM10 4h4v16h-4zM16 5l4-1 1 15-4 1z"/>',
    "box": '<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9zM4 7.5l8 4.5 8-4.5M12 12v9"/>',
    "bug": '<rect x="8" y="8" width="8" height="11" rx="4"/><path d="M9 5l2 3M15 5l-2 3M8 12H4M20 12h-4M8 16l-3 2M16 16l3 2"/>',
}

THEMES = {
    "light": {"ink": "#1f2328", "weak": "#656d76", "line": "#d0d7de", "accent": "#4f56d3", "done": "#1a7f37", "ground": "#ffffff"},
    "dark": {"ink": "#e6edf3", "weak": "#8d96a0", "line": "#3d444d", "accent": "#8b93ff", "done": "#3fb950", "ground": "#0d1117"},
}

WIDTH, HEIGHT = 900, 176
FIRST, APART, LINE = 78, 124, 70


def text(x, y, size, color, said, weight=400):
    return f'<text x="{x}" y="{y}" text-anchor="middle" font-size="{size}" font-weight="{weight}" fill="{color}">{said}</text>'


def step(x, entry, color):
    name, first, second, icon, state = entry
    now = state == "now"
    edge = {"done": color["done"], "now": color["accent"]}.get(state, color["line"])
    stroke = {"done": color["done"], "now": color["ground"]}.get(state, color["weak"])
    ink = color["ink"] if state in ("done", "now") else color["weak"]
    return [
        f'<circle cx="{x}" cy="{LINE}" r="{30 if now else 24}" fill="{color["accent"] if now else color["ground"]}" '
        f'stroke="{edge}" stroke-width="2.5"/>',
        f'<g transform="translate({x - 12} {LINE - 12})" fill="none" stroke="{stroke}" stroke-width="1.8" '
        f'stroke-linecap="round" stroke-linejoin="round">{ICONS[icon]}</g>',
        text(x, LINE + 54, 16, color["accent"] if now else ink, name, 700),
        text(x, LINE + 74, 13, ink, first),
        text(x, LINE + 91, 13, ink, second),
    ]


def drawing(color):
    places = [FIRST + i * APART for i in range(len(STEPS))]
    states = [entry[4] for entry in STEPS]
    now = states.index("now")

    def middle(state):
        of_state = [x for x, s in zip(places, states) if s == state]
        return sum(of_state) / len(of_state)

    lines = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}" viewBox="0 0 {WIDTH} {HEIGHT}" '
        'font-family="-apple-system,Segoe UI,Helvetica,Arial,sans-serif">',
        f'<path d="M{places[0]} {LINE}H{places[now]}" stroke="{color["done"]}" stroke-width="4"/>',
        f'<path d="M{places[now]} {LINE}H{places[-1]}" stroke="{color["line"]}" stroke-width="4" stroke-dasharray="2 9" '
        'stroke-linecap="round"/>',
    ]
    for x, entry in zip(places, STEPS):
        lines += step(x, entry, color)
    lines += [
        text(middle("done"), 24, 13, color["done"], "Released"),
        text(places[now], 24, 13, color["accent"], "In progress", 600),
        text(middle("next"), 24, 13, color["weak"], "Next"),
        "</svg>",
    ]
    return "\n".join(lines) + "\n"


for theme, color in THEMES.items():
    (IMAGES / f"roadmap-{theme}.svg").write_bytes(drawing(color).encode("utf-8"))
