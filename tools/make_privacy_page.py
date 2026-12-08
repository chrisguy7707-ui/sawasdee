#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Turn docs/store/PRIVACY_POLICY.md into the web page site/privacy/index.html.

The page is what the store listings link to (GitHub Pages). Edit the Markdown, then run:
    python3 tools/make_privacy_page.py
Only the policy itself is published: everything from the first "## " heading on (the note at the
top of the Markdown file is for us, not for readers). Handles the small Markdown subset the policy
uses: ## / ### headings, paragraphs, numbered lists, **bold**, [links](url), --- rules.
"""
import html
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC = ROOT / "docs" / "store" / "PRIVACY_POLICY.md"
OUT = ROOT / "site" / "privacy" / "index.html"


def inline(text: str) -> str:
    t = html.escape(text, quote=False)
    t = re.sub(r"\*\*(.+?)\*\*", r"<strong>\1</strong>", t)
    t = re.sub(r"\[([^\]]+)\]\((https?://[^)\s]+)\)", r'<a href="\2">\1</a>', t)
    return t


def convert(md: str) -> str:
    lines = md.splitlines()
    start = next(i for i, l in enumerate(lines) if l.startswith("## "))
    out, para, items = [], [], []

    def flush():
        nonlocal para, items
        if para:
            out.append("<p>" + "<br>\n".join(inline(p) for p in para) + "</p>")
            para = []
        if items:
            out.append("<ol>\n" + "\n".join(f"<li>{inline(i)}</li>" for i in items) + "\n</ol>")
            items = []

    for line in lines[start:]:
        s = line.strip()
        if not s:
            flush()
        elif s == "---":
            flush()
            out.append("<hr>")
        elif s.startswith("### "):
            flush()
            out.append(f"<h3>{inline(s[4:])}</h3>")
        elif s.startswith("## "):
            flush()
            lang = ' lang="en"' if re.search(r"[A-Za-z]{4,}", s) and not re.search(r"[가-힣]{4,}", s) else ""
            out.append(f"<h2{lang}>{inline(s[3:])}</h2>")
        elif re.match(r"\d+\. ", s):
            if para:
                flush()
            items.append(re.sub(r"^\d+\. ", "", s))
        else:
            if items:
                flush()
            para.append(s)
    flush()
    return "\n".join(out)


PAGE = """<!DOCTYPE html>
<html lang="ko">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>사왓디 개인정보 처리방침 · Sawasdee Privacy Policy</title>
<style>
  :root {{ color-scheme: light dark; --fg: #1d1d2b; --muted: #5d5f73; --bg: #f6f6fb; --card: #ffffff; --line: #e3e3ee; --accent: #5146e5; }}
  @media (prefers-color-scheme: dark) {{ :root {{ --fg: #ececf3; --muted: #a4a6b8; --bg: #121320; --card: #1c1d2e; --line: #2e3047; --accent: #8f88ff; }} }}
  body {{ margin: 0; background: var(--bg); color: var(--fg); font: 16px/1.7 -apple-system, "Apple SD Gothic Neo", "Noto Sans KR", "Malgun Gothic", sans-serif; }}
  main {{ max-width: 720px; margin: 0 auto; padding: 32px 20px 64px; }}
  article {{ background: var(--card); border: 1px solid var(--line); border-radius: 16px; padding: 8px 28px 24px; }}
  h2 {{ font-size: 1.45rem; margin: 28px 0 8px; }}
  h3 {{ font-size: 1.05rem; margin: 24px 0 4px; }}
  p, li {{ color: var(--fg); }}
  ol {{ padding-left: 1.3em; }}
  li {{ margin: 6px 0; }}
  a {{ color: var(--accent); }}
  hr {{ border: 0; border-top: 1px solid var(--line); margin: 32px 0 8px; }}
  footer {{ color: var(--muted); font-size: 0.85rem; text-align: center; margin-top: 20px; }}
</style>
</head>
<body>
<main>
<article>
{body}
</article>
<footer>사왓디 · 한국인을 위한 태국어</footer>
</main>
</body>
</html>
"""


def main() -> int:
    md = SRC.read_text(encoding="utf-8")
    body = convert(md)
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(PAGE.format(body=body), encoding="utf-8")
    left = re.findall(r"\[(?:문의 이메일|contact email)\]", body)
    print(f"wrote {OUT.relative_to(ROOT)}")
    if left:
        print(f"아직 비어 있는 칸: {len(left)}곳 (문의 이메일) — 채우기 전에는 공개하지 마세요")
    return 0


if __name__ == "__main__":
    sys.exit(main())
