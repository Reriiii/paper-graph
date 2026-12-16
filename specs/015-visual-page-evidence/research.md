# Release 9 design decisions

The preceding image route decodes one substantial embedded raster. A rendered page retains vector artwork and shows multiple regions in context. Keep the raster route for existing highly targeted questions, and render only an explicit page or a page located through a unique printed caption. This avoids rasterizing an entire document and gives each visual answer a reopenable citation.

PDF Oxide exposes a pixel-limited Rust renderer. The worker's deadline, output limit, and semaphore apply to page renders. The model receives only the selected visual asset and the question. Existing text retrieval remains available for questions outside the visual scope. [Rendering API](https://docs.rs/pdf_oxide/latest/pdf_oxide/rendering/fn.render_page.html)
