#!/usr/bin/env python3
"""Render paper/PAPER.md to paper/PAPER.pdf with reportlab.

No system LaTeX/pandoc is available, so this is a pragmatic arXiv-style
single-column renderer: headings, paragraphs, bullets, code blocks and tables.

Usage: uv run --python 3.12 --with reportlab python scripts/make_paper_pdf.py
"""
import html
import os
import re

from reportlab.lib import colors
from reportlab.lib.pagesizes import LETTER
from reportlab.lib.styles import ParagraphStyle, getSampleStyleSheet
from reportlab.lib.units import inch
from reportlab.platypus import PageBreak, Paragraph, Preformatted, SimpleDocTemplate, Spacer, Table, TableStyle

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def inline(text):
    text = html.escape(text)
    text = re.sub(r"`([^`]+)`", r'<font face="Courier">\1</font>', text)
    text = re.sub(r"\*\*([^*]+)\*\*", r"<b>\1</b>", text)
    text = re.sub(r"\*([^*]+)\*", r"<i>\1</i>", text)
    return text


def main():
    import argparse

    ap = argparse.ArgumentParser()
    ap.add_argument("--src", default=os.path.join(ROOT, "paper/PAPER.md"))
    ap.add_argument("--out", default=None, help="default: the source with .pdf")
    args = ap.parse_args()
    SRC = args.src
    DST = args.out or os.path.splitext(SRC)[0] + ".pdf"

    styles = getSampleStyleSheet()
    body = ParagraphStyle("body", parent=styles["BodyText"], fontName="Times-Roman", fontSize=10.5, leading=14, spaceAfter=6)
    h1 = ParagraphStyle("h1", parent=styles["Title"], fontName="Times-Bold", fontSize=18, leading=22, spaceAfter=14)
    h2 = ParagraphStyle("h2", parent=styles["Heading2"], fontName="Times-Bold", fontSize=14, leading=18, spaceBefore=12, spaceAfter=6)
    h3 = ParagraphStyle("h3", parent=styles["Heading3"], fontName="Times-Bold", fontSize=12, leading=15, spaceBefore=8, spaceAfter=4)
    bullet = ParagraphStyle("bullet", parent=body, leftIndent=14, bulletIndent=4)
    cell = ParagraphStyle("cell", parent=body, fontSize=8.5, leading=10.5, spaceAfter=0)
    mono = ParagraphStyle("mono", parent=styles["Code"], fontName="Courier", fontSize=8.5, leading=10.5)

    lines = open(SRC).read().splitlines()
    flow = []
    i = 0
    while i < len(lines):
        line = lines[i]
        if line.startswith("```"):
            block = []
            i += 1
            while i < len(lines) and not lines[i].startswith("```"):
                block.append(lines[i])
                i += 1
            flow.append(Preformatted("\n".join(block), mono))
            flow.append(Spacer(1, 6))
        elif line.startswith("|") and i + 1 < len(lines) and re.match(r"^\|[\s:|-]+\|$", lines[i + 1]):
            rows = []
            header = [c.strip() for c in line.strip("|").split("|")]
            i += 2
            while i < len(lines) and lines[i].startswith("|"):
                rows.append([Paragraph(inline(c.strip()), cell) for c in lines[i].strip("|").split("|")])
                i += 1
            data = [[Paragraph(f"<b>{html.escape(h)}</b>", cell) for h in header]] + rows
            widths = None
            table = Table(data, repeatRows=1, colWidths=widths, hAlign="LEFT")
            table.setStyle(
                TableStyle(
                    [
                        ("GRID", (0, 0), (-1, -1), 0.4, colors.grey),
                        ("BACKGROUND", (0, 0), (-1, 0), colors.whitesmoke),
                        ("VALIGN", (0, 0), (-1, -1), "TOP"),
                        ("LEFTPADDING", (0, 0), (-1, -1), 3),
                        ("RIGHTPADDING", (0, 0), (-1, -1), 3),
                    ]
                )
            )
            flow.append(table)
            flow.append(Spacer(1, 8))
        elif line.startswith("### "):
            flow.append(Paragraph(inline(line[4:]), h3))
            i += 1
        elif line.startswith("## "):
            flow.append(Paragraph(inline(line[3:]), h2))
            i += 1
        elif line.startswith("# "):
            flow.append(Paragraph(inline(line[2:]), h1))
            i += 1
        elif line.startswith("- "):
            flow.append(Paragraph(inline(line[2:]), bullet, bulletText="\u2022"))
            i += 1
        elif line.strip() == "":
            i += 1
        else:
            flow.append(Paragraph(inline(line), body))
            i += 1

    doc = SimpleDocTemplate(DST, pagesize=LETTER, leftMargin=0.9 * inch, rightMargin=0.9 * inch, topMargin=0.9 * inch, bottomMargin=0.9 * inch, title="Anax")
    doc.build(flow)
    print("wrote", DST)


if __name__ == "__main__":
    main()
