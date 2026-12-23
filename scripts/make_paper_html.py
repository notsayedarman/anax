#!/usr/bin/env python3
"""Render the paper Markdown files to self-contained HTML.

The H1 becomes the displayed title; a spicy title can be supplied per paper
while the original (sober) title stays visible as the subtitle - the arXiv
metadata should keep the sober one.

Usage:
  python3 scripts/make_paper_html.py
"""

import html
import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parent.parent

# Displayed title per paper. The original H1 stays as the subtitle.
SPICY = {
    "PAPER.md": "The Mind in a File: How a 1.46B Runtime Learns Without Touching Its Weights",
    "EQUAL-BYTES.md": "Same Bytes, Twice the Answers - and Where It Dies",
    "NEGATIVE-RESULTS.md": "Five Things That Don't Work in Memory-Centric Agents (Measured, Not Guessed)",
    "BRANCHING.md": "One Fork for the Whole Mind: The Agent Memory Nobody Unified",
    "MERGED-MEASUREMENT.md": "Same Bytes, Twice the Answers - What Method Memory Buys, and What It Does Not",
    "MERGED-SYSTEMS.md": "The Mind in a File: A Runtime That Forks Its Memory and Its Brain Together",
}

STYLE = """
:root { --paper:#F4F1E8; --ink:#191813; --muted:#56534A; --faint:#7C776A;
        --accent:#2D5A4C; --rule:#D4CEC0; --negative:#8A3B32; }
* { box-sizing:border-box; }
body { margin:0; background:var(--paper); color:var(--ink);
       font-family:Georgia, 'Times New Roman', serif; line-height:1.6; }
main { max-width: 52rem; margin: 0 auto; padding: 4rem 1.5rem 6rem; }
h1 { font-size: clamp(2rem, 5vw, 3.2rem); line-height:1.08; margin:0 0 .4rem; letter-spacing:-.02em; }
.subtitle { font-style: italic; color: var(--muted); margin: 0 0 .3rem; font-size: 1.1rem; }
.meta { font-family: 'SFMono-Regular', Consolas, monospace; font-size:.8rem; color:var(--faint);
        text-transform:uppercase; letter-spacing:.12em; margin: 0 0 2.5rem;
        border-bottom:1px solid var(--rule); padding-bottom:1.2rem; }
h2 { font-size:1.6rem; margin:2.6rem 0 .8rem; border-top:1px solid var(--rule); padding-top:1.4rem; }
h3 { font-size:1.2rem; margin:1.8rem 0 .5rem; color:var(--accent); }
p { margin:.7rem 0; }
code { font-family:'SFMono-Regular', Consolas, monospace; font-size:.88em;
       background:#ECE8DC; padding:.1em .35em; }
pre { background:#191813; color:#EDE9DD; padding:1rem 1.2rem; overflow-x:auto;
      font-size:.82rem; line-height:1.5; }
pre code { background:none; padding:0; color:inherit; }
table { width:100%; border-collapse:collapse; margin:1.2rem 0; font-size:.9rem; }
th, td { text-align:left; padding:.45rem .6rem; border-bottom:1px solid var(--rule); vertical-align:top; }
th { font-family:'SFMono-Regular', Consolas, monospace; font-size:.72rem; text-transform:uppercase;
     letter-spacing:.08em; color:var(--faint); font-weight:400; }
ul, ol { padding-left:1.3rem; }
li { margin:.3rem 0; }
a { color:var(--accent); }
em { color:var(--muted); }
"""


def inline(text):
    text = html.escape(text, quote=False)
    text = re.sub(r"`([^`]+)`", r"<code>\1</code>", text)
    text = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", text)
    text = re.sub(r"\[([^\]]+)\]\((https?://[^)\s]+)\)", r'<a href="\2">\1</a>', text)
    return text


def render(markdown, spicy):
    lines = markdown.splitlines()
    out = ["<main>"]
    title_used = False
    i = 0
    while i < len(lines):
        line = lines[i]
        if line.startswith("```"):
            block = []
            i += 1
            while i < len(lines) and not lines[i].startswith("```"):
                block.append(lines[i])
                i += 1
            i += 1
            out.append(f"<pre><code>{html.escape(chr(10).join(block))}</code></pre>")
            continue
        if line.startswith("|"):
            rows = []
            while i < len(lines) and lines[i].startswith("|"):
                rows.append(lines[i])
                i += 1
            out.append("<table>")
            for n, row in enumerate(rows):
                cells = [c.strip() for c in row.strip().strip("|").split("|")]
                if all(re.fullmatch(r":?-{2,}:?", c) for c in cells if c):
                    continue
                tag = "th" if n == 0 else "td"
                out.append("<tr>" + "".join(f"<{tag}>{inline(c)}</{tag}>" for c in cells) + "</tr>")
            out.append("</table>")
            continue
        if m := re.match(r"^(#{1,4})\s+(.*)$", line):
            level, text = len(m[1]), m[2]
            if level == 1 and not title_used:
                title_used = True
                out.append(f"<h1>{html.escape(spicy or text)}</h1>")
                out.append(f'<p class="subtitle">{inline(text)}</p>')
                out.append('<p class="meta">Sayed Arman · Independent researcher · 2026-12-23 · draft</p>')
            else:
                out.append(f"<h{level}>{inline(text)}</h{level}>")
            i += 1
            continue
        if re.match(r"^\s*[-*]\s+", line):
            out.append("<ul>")
            while i < len(lines) and re.match(r"^\s*[-*]\s+", lines[i]):
                out.append(f"<li>{inline(re.sub(r'^\\s*[-*]\\s+', '', lines[i]))}</li>")
                i += 1
            out.append("</ul>")
            continue
        if line.strip():
            paragraph = [line]
            i += 1
            while i < len(lines) and lines[i].strip() and not re.match(r"^(#{1,4}\s|\||```|\s*[-*]\s)", lines[i]):
                paragraph.append(lines[i])
                i += 1
            out.append(f"<p>{inline(' '.join(paragraph))}</p>")
            continue
        i += 1
    out.append("</main>")
    return (
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">"
        "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">"
        f"<title>{html.escape(spicy)}</title><style>{STYLE}</style></head><body>"
        + "\n".join(out)
        + "</body></html>\n"
    )


def main():
    for name in ("PAPER.md", "EQUAL-BYTES.md", "NEGATIVE-RESULTS.md", "BRANCHING.md", "MERGED-MEASUREMENT.md", "MERGED-SYSTEMS.md"):
        source = ROOT / "paper" / name
        target = source.with_suffix(".html")
        target.write_text(render(source.read_text(), SPICY.get(name)))
        print(f"wrote {target.relative_to(ROOT)} ({target.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
