# Document continuity fixtures

These are ProjectAtlas-authored sample tables. The ordinary tagged PDFs cover two independent exporters. The untagged Chromium PDF contains the same visible lines as its tagged counterpart. The untagged 600-row Writer table exercises a bounded stop after admission and retains the rest of the repository index.

| Fixture | Exporter | Pages |
| --- | --- | --- |
| `tagged-table.pdf` | Chromium 153.0.8010.12 with tagging | 4 |
| `untagged-table.pdf` | Chromium 153.0.8010.12 without tagging | 4 |
| `tagged-writer-inventory.pdf` | LibreOffice Writer 26.2.7.3 with tagging | 4 |
| `inventory-600.pdf` | LibreOffice Writer 26.2.7.3 without tagging | 12 |

The PDFs embed subsets of Liberation Serif and, in Writer exports, Liberation Sans Bold. The test data includes no standalone font files. See [Liberation Fonts](https://github.com/liberationfonts/liberation-fonts) and the [SIL Open Font License embedding guidance](https://openfontlicense.org/how-to-use-ofl-fonts/).

## Recreate the input documents

```python
from pathlib import Path

rows = "".join(
    f"<tr><td>Row {number}</td><td>Value</td><td>{number}.00 EUR</td></tr>"
    for number in range(1, 151)
)
Path("table-150.html").write_bytes(
    f'<!doctype html><meta charset="utf-8"><body><table>{rows}</table></body>'.encode()
)

def writer_row(*values):
    cells = "".join(
        f"<table:table-cell><text:p>{value}</text:p></table:table-cell>" for value in values
    )
    return f"<table:table-row>{cells}</table:table-row>"

for size in (200, 600):
    rows = "".join(
        writer_row(f"Sample item {number:03d}", f"Storage room {number % 8 + 1}", 10 + number // 3)
        for number in range(1, size + 1)
    )
    source = (
        "<?xml version='1.0' encoding='utf-8'?>\n"
        '<office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"'
        ' xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"'
        ' xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"'
        ' office:version="1.3" office:mimetype="application/vnd.oasis.opendocument.text">'
        '<office:body><office:text><text:h text:outline-level="1">Inventory report</text:h>'
        '<table:table table:name="Inventory"><table:table-column table:number-columns-repeated="3" />'
        f'<table:table-header-rows>{writer_row("Item", "Area", "Count")}</table:table-header-rows>'
        f"{rows}</table:table></office:text></office:body></office:document>"
    )
    Path(f"inventory-{size}.fodt").write_bytes(source.encode())
```

In Playwright Chromium, load the HTML with `page.setContent` and export both PDFs with `page.pdf`, setting `tagged` to `true` and `false` respectively and retaining `printBackground: true`. For the Writer fixtures, export the 200-row document with `UseTaggedPDF` set to `true` and the 600-row document with it set to `false`.

The tests load the checked-in PDF bytes so they can run without either exporter. When regenerating, check the page count, extracted line order, page-local locators, and the 600-row coverage result. PDF timestamps and document identifiers can change between exports.
