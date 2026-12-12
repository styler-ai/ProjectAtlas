# Unchanged PDF upgrade fixture

`inventory.pdf` is a five-page, untagged LibreOffice Writer export of a synthetic 250-row inventory. The columns are Item, Description, Location, and Value. The final row contains `Sample item 250 Storage room 3 93`. This fixture was created for ProjectAtlas #796 and contains synthetic data. Its SHA-256 is `75ad78d6fe36b6822d6f5d087619c092e864c67a690af3cc300e5aa3d5f21c4e`.

The published v0.5.1 and the Memory Atlas-capable #802 installer rehearsal wrote a file-local execution-fuel gap while continuing to index the companion source. The repaired runtime recovers the unchanged PDF in one ordinary upgrade and watch, with 256 indexed blocks and a final locator of `pdf:page=5;text-span=1648..1681`.
