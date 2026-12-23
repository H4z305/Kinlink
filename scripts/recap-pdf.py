"""Check Chromium output with PDFium and keep a raster for manual shaping review."""
from pathlib import Path
import re
import pypdfium2 as pdfium

for lang, expected in {
    "en": ["Majlis recap", "A weekend walking guide", "Where do we meet?", "Review route 3"],
    "ar": ["ملخص المجلس", "دليل للمشي في عطلة نهاية الأسبوع", "أين نلتقي؟", "مراجعة المسار 3"],
}.items():
    base = Path("screenshots/v1-4") / f"recap-{lang}"
    md = base.with_suffix(".md").read_text(encoding="utf8")
    assert md.count("\n## ") == 8
    with pdfium.PdfDocument(base.with_suffix(".pdf")) as doc:
        assert len(doc) == 1
        page = doc[0]
        text = page.get_textpage().get_text_range()
        assert "wadi/guide" in text
        for item in expected:
            assert item in text and item in md.replace("\\", ""), (item, text)
        for heading in re.findall(r"^## (.+)$", md, re.MULTILINE):
            assert heading in text
        full = re.search(r"[0-9a-f]{64}", md)[0]
        assert full[:12] in text and full not in text and text.lstrip().startswith("Kinlink")
        assert not re.search(r"[\u0660-\u0669\u06f0-\u06f9]|PRIVATE-PEER-PROSE", text + md)
        page.render(scale=1.5).to_pil().save(base.with_name(base.name + "-pdf.png"))
    print(f"PASS {lang} single-page recap, extracted headings, goal, question, next step, brand, short hash (full one in Markdown) and Western digits")