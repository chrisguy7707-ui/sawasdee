#!/usr/bin/env python3
"""Makes one Excel workbook for the native Thai reviewer.

Run from the app folder (after `cargo build`):
    python3 tools/make_review_workbook.py

Writes docs/review/sawasdee-thai-review.xlsx with these sheets:
    안내 Guide        how to fill it in (Korean and English)
    단어·문장          every word, sentence and letter (same rows as sawasdee-review.csv)
    대화 장면          conversation scenes and short question-and-answer pairs
    숫자·시간          prices, times, weekdays, dates, phone numbers as the app reads them
    단원 요점          the grammar tip cards shown before each unit
    헷갈리는 말        word pairs Korean speakers mix up
Every sheet ends with the empty review columns (Correct? O/X, Correction, Notes).
Uses only the Python standard library (the xlsx is written by hand).
Run tools/export_review_sheet.py too if you also want the audio zip; the file names in the
"녹음 파일" column match that zip.
"""
import os
import subprocess
import sys
import zipfile
from xml.sax.saxutils import escape

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import export_review_sheet as ers  # noqa: E402

OUT = os.path.join(ers.OUT, "sawasdee-thai-review.xlsx")
REVIEW = ["맞음? O/X (Correct?)", "수정 제안 (Correction)", "메모 (Notes)"]

GUIDE = [
    ("사왓디 태국어 검수표 · Sawasdee Thai review sheet", "title"),
    ("", None),
    ("한국인을 위한 태국어 학습 앱 '사왓디'에 들어가는 태국어 전부입니다.", None),
    ("This workbook holds all the Thai in 'Sawasdee', a Thai-learning app for Korean speakers.", None),
    ("", None),
    ("채우는 법 · How to fill it in", "head"),
    ("각 줄 오른쪽 노란 칸 세 개만 채워 주세요. · Please fill only the three yellow columns on the right of each row.", None),
    ("  맞음? O/X — 맞으면 O, 고칠 곳이 있으면 X · O if correct, X if something is wrong", None),
    ("  수정 제안 — X일 때 올바른 태국어(또는 발음·뜻) · the right Thai (or tone, meaning) when X", None),
    ("  메모 — 더 자연스러운 표현, 지역·상황에 따른 차이 등 · anything else (more natural wording, usage notes)", None),
    ("", None),
    ("무엇을 보나요 · What to check", "head"),
    ("1. 태국어가 맞고 자연스러운가 · Is the Thai correct and natural?", None),
    ("2. 성조 표시(↑ 높음 ↓ 낮음 → 가운데 ↗ 올림 ↘ 내림)가 맞는가 · Are the tone marks right? (H/M/L/R/F)", None),
    ("3. 한글 발음이 한국인이 따라 읽기에 무리 없는 근사치인가 · Is the Hangul a fair approximation? (optional if you don't read Korean)", None),
    ("4. 한국어 뜻이 맞는가 · Is the Korean meaning right? (optional if you don't read Korean)", None),
    ("남성형·여성형: ครับ/ค่ะ, ผม/ฉัน처럼 말하는 사람에 따라 달라지는 줄은 두 칸에 모두 적었습니다. · Male and female forms are both given where they differ.", None),
    ("", None),
    ("우선순위 · Priority (if time is short)", "head"),
    ("1. '단어·문장' 시트에서 주황색 줄 (작성자가 특히 확신 없는 줄) · Orange rows in '단어·문장' (author unsure)", None),
    ("2. '단어·문장'의 단원 1~10 · Units 1–10 (what learners see first)", None),
    ("3. '대화 장면', '숫자·시간' · Conversation scenes, numbers and times", None),
    ("4. 나머지 단원, '단원 요점', '헷갈리는 말' · Everything else", None),
    ("음성(mp3)은 선택입니다. AI가 만든 음성이라 성조가 틀린 것이 있으면 '녹음 파일' 이름과 함께 메모해 주세요.", None),
    ("Audio (mp3, AI-generated) is optional. If a clip sounds wrong, note its file name from the '녹음 파일' column.", None),
    ("", None),
    ("시트 · Sheets", "head"),
]


def col(n):
    s = ""
    n += 1
    while n:
        n, r = divmod(n - 1, 26)
        s = chr(65 + r) + s
    return s


def cell(ref, value, style):
    v = escape(str(value)).replace("\n", "&#10;")
    return f'<c r="{ref}" t="inlineStr" s="{style}"><is><t xml:space="preserve">{v}</t></is></c>'


def sheet_xml(header, rows, widths, row_style=None, guide=False):
    """header: list of column names; rows: lists of strings. The last len(REVIEW) columns are review columns."""
    n = len(header)
    first_review = n - len(REVIEW) if header else n
    out = []
    if header:
        out.append('<row r="1">' + "".join(cell(f"{col(c)}1", h, 1) for c, h in enumerate(header)) + "</row>")
    start = 2 if header else 1
    for i, r in enumerate(rows):
        rn = start + i
        base = row_style(r) if row_style else 4
        cells = []
        for c in range(n if header else len(r)):
            v = r[c] if c < len(r) else ""
            style = (2 if c >= first_review else base) if header else base
            if v == "" and style == 4:
                continue
            cells.append(cell(f"{col(c)}{rn}", v, style))
        out.append(f'<row r="{rn}">' + "".join(cells) + "</row>")
    cols = "".join(f'<col min="{i + 1}" max="{i + 1}" width="{w}" customWidth="1"/>' for i, w in enumerate(widths))
    pane = "" if guide else '<pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/>'
    filt = f'<autoFilter ref="A1:{col(n - 1)}{len(rows) + 1}"/>' if header else ""
    return (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
        '<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">'
        f'<sheetViews><sheetView workbookViewId="0">{pane}</sheetView></sheetViews>'
        f"<cols>{cols}</cols><sheetData>{''.join(out)}</sheetData>{filt}"
        '<pageSetup orientation="landscape"/></worksheet>'
    )


STYLES = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
<fonts count="4"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font>
<font><b/><sz val="16"/><name val="Calibri"/></font><font><b/><sz val="12"/><name val="Calibri"/></font></fonts>
<fills count="5"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill>
<fill><patternFill patternType="solid"><fgColor rgb="FFDCE6F1"/></patternFill></fill>
<fill><patternFill patternType="solid"><fgColor rgb="FFFFF2CC"/></patternFill></fill>
<fill><patternFill patternType="solid"><fgColor rgb="FFFCE4D6"/></patternFill></fill></fills>
<borders count="2"><border/><border><left style="thin"><color rgb="FFBFBFBF"/></left><right style="thin"><color rgb="FFBFBFBF"/></right>
<top style="thin"><color rgb="FFBFBFBF"/></top><bottom style="thin"><color rgb="FFBFBFBF"/></bottom></border></borders>
<cellStyleXfs count="1"><xf/></cellStyleXfs>
<cellXfs count="7">
<xf/>
<xf fontId="1" fillId="2" borderId="1" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment wrapText="1" vertical="center"/></xf>
<xf fillId="3" borderId="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment wrapText="1" vertical="top"/></xf>
<xf fillId="4" borderId="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment wrapText="1" vertical="top"/></xf>
<xf borderId="1" applyBorder="1" applyAlignment="1"><alignment wrapText="1" vertical="top"/></xf>
<xf fontId="2" applyFont="1"/>
<xf fontId="3" applyFont="1"/>
</cellXfs></styleSheet>"""


def dump(flag):
    return [(l.split("\t") + [""] * 9)[:9] for l in subprocess.check_output([ers.BIN, flag], text=True).splitlines() if l.strip()]


def main():
    if not os.path.exists(ers.BIN):
        sys.exit("Run `cargo build` first.")
    content = dump("--dump-content")
    extra = dump("--dump-extra")
    clip = {text: name for text, _src, name in ers.audio_plan(content)}

    def shaky(r):
        kind, thai = r[0], r[3].replace(" ", "")
        return (kind == "문장" and thai in ers.SHAKY_SENTENCES) or (kind == "단어" and thai in ers.SHAKY_WORDS) or (kind == "자음" and r[2] in ers.SHAKY_LETTERS)

    words = []
    for r in content:
        files = " / ".join(dict.fromkeys(clip[t] for t in (r[3].strip(), r[4].strip()) if t in clip))
        words.append(r[:8] + [files, "예 (yes)" if shaky(r) else ""] + [""] * 3)
    words_head = ers.HEADER[:8] + ["녹음 파일 (Audio file)", ers.HEADER[8]] + REVIEW

    def part(name):
        return [r for r in extra if r[0] == name]

    scenes = [[r[1], r[2], r[6], r[3], r[4], r[5], r[7], r[8]] + [""] * 3 for r in part("대화 장면")]
    scenes_head = ["장면 (Scene)", "순서 (Turn)", "상황 · 상대가 하는 말 (Situation / what the other person says)",
                   "태국어 · 남성형 (Thai, male)", "태국어 · 여성형 (Thai, female)", "한글 발음 (Hangul)",
                   "한국어 뜻 (Korean meaning)", "출처 (Source row)"] + REVIEW
    numbers = [[r[1], r[2], r[3], r[5], r[6], r[7], r[8]] + [""] * 3 for r in part("숫자·시간")]
    numbers_head = ["종류 (Kind)", "번호 (No.)", "태국어 (Thai)", "한글 발음 (Hangul)", "성조 (Tones)",
                    "한국어 뜻 (Korean meaning)", "메모 (Author note)"] + REVIEW
    tips = [[r[1], r[2], r[7]] + [""] * 3 for r in part("단원 요점")]
    tips_head = ["단원 (Unit)", "번호 (No.)", "요점 — 앱에 보이는 문장 (Tip as shown in the app, Korean with Thai examples)"] + REVIEW
    conf = [[r[1], r[2], r[3], r[7], r[6]] + [""] * 3 for r in part("헷갈리는 말")]
    conf_head = ["묶음 (Group)", "번호 (No.)", "태국어 (Thai)", "언제 쓰나 (When to use, Korean)", "예 (Example: Thai · Korean)"] + REVIEW

    n_shaky = sum(1 for r in words if r[9])
    sheets = [
        ("단어·문장", words_head, words, [9, 16, 6, 30, 30, 22, 12, 26, 22, 10, 10, 30, 24],
         lambda r: 3 if r[9] else 4,
         f"단어·글자·문장 {len(words):,}줄 (주황색 {n_shaky}줄 = 작성자가 특히 확신 없음) · {len(words):,} words, letters, sentences ({n_shaky} orange = author unsure)"),
        ("대화 장면", scenes_head, scenes, [26, 7, 40, 30, 30, 22, 26, 14, 10, 30, 24], None,
         f"대화 장면 {len(scenes)}줄: 앞 줄의 상황이나 상대 말에 대한 대답이 자연스러운지 · {len(scenes)} scene turns: is the reply natural after the situation / other person's line?"),
        ("숫자·시간", numbers_head, numbers, [10, 6, 34, 26, 16, 22, 26, 10, 30, 24], None,
         f"숫자·시간 {len(numbers)}줄: 가격·시각·요일·날짜·전화번호를 읽는 법 · {len(numbers)} rows: how the app reads prices, times, weekdays, dates, phone numbers"),
        ("단원 요점", tips_head, tips, [24, 6, 80, 10, 30, 24], None,
         f"단원 요점 {len(tips)}줄: 설명과 태국어 예가 맞는지 · {len(tips)} tip cards: are the explanation and the Thai examples right?"),
        ("헷갈리는 말", conf_head, conf, [22, 6, 14, 40, 40, 10, 30, 24], None,
         f"헷갈리는 말 {len(conf)}줄: 뜻 구분과 예문이 맞는지 · {len(conf)} rows of easily confused words: are the distinctions and examples right?"),
    ]

    guide_rows = [[t] for t, _ in GUIDE] + [[f"  {name} — {desc}"] for name, *_x, desc in sheets]
    guide_styles = [5 if s == "title" else 6 if s == "head" else 0 for _t, s in GUIDE] + [0] * len(sheets)
    it = iter(guide_styles)
    guide = sheet_xml([], guide_rows, [140], row_style=lambda r: next(it), guide=True)

    all_sheets = [("안내 Guide", guide)] + [
        (name, sheet_xml(head, rows, widths, style)) for name, head, rows, widths, style, _d in sheets
    ]
    with zipfile.ZipFile(OUT, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("[Content_Types].xml",
                   '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
                   '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
                   '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
                   '<Default Extension="xml" ContentType="application/xml"/>'
                   '<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>'
                   '<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>'
                   + "".join(f'<Override PartName="/xl/worksheets/sheet{i + 1}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>' for i in range(len(all_sheets)))
                   + "</Types>")
        z.writestr("_rels/.rels",
                   '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
                   '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
                   '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>'
                   "</Relationships>")
        z.writestr("xl/workbook.xml",
                   '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
                   '<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>'
                   + "".join(f'<sheet name="{escape(n)}" sheetId="{i + 1}" r:id="rId{i + 1}"/>' for i, (n, _x) in enumerate(all_sheets))
                   + "</sheets></workbook>")
        z.writestr("xl/_rels/workbook.xml.rels",
                   '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
                   '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
                   + "".join(f'<Relationship Id="rId{i + 1}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{i + 1}.xml"/>' for i in range(len(all_sheets)))
                   + f'<Relationship Id="rId{len(all_sheets) + 1}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>'
                   "</Relationships>")
        z.writestr("xl/styles.xml", STYLES)
        for i, (_n, xml) in enumerate(all_sheets):
            z.writestr(f"xl/worksheets/sheet{i + 1}.xml", xml)
    total = sum(len(s[2]) for s in sheets)
    print(f"{total:,} rows in {len(sheets)} sheets -> {os.path.relpath(OUT, ers.APP)} ({os.path.getsize(OUT) / 1e3:.0f} KB)")
    for name, _h, rows, *_x in sheets:
        print(f"  {name}: {len(rows)}")


if __name__ == "__main__":
    main()
