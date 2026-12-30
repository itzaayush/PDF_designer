# Vendored libraries

Copies of four open-source libraries, built instead of the published versions. The fixes come from
[PdfCraft](https://github.com/storytold/pdfcraft); examples and the libraries' own tests are left out.

| Library | Licence | Why there is a copy |
|---|---|---|
| `lopdf` 0.45.0 | MIT | Damaged or hostile PDFs can't make it allocate gigabytes or overflow |
| `vello_common` 0.0.8 | Apache-2.0 OR MIT | Faster clipping on large drawings, bounded memory |
| `vello_cpu` 0.0.8 | Apache-2.0 OR MIT | Stops cleanly instead of failing when a page is too complex |
| `edit-session` 0.1.0-alpha.2 | MIT OR Apache-2.0 | Unchanged; holds unsaved edits in Document Properties |
