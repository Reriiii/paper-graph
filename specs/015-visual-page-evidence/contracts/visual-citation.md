# Visual citation contract

Chat emits the existing Sources and Completed events. An accepted page observation has one live citation with its paper, passage, and one-based physical page. The saved passage identifies a page render or an existing embedded image. Caption keys are optional and originate in the same PDF page.

The existing `GET /files/region/{paper}/{passage}` endpoint checks the paper and passage association, then returns a preview of the stored asset type. A missing or nonvisual passage yields a missing-source response. The citation reader also links to the original PDF page.

Any request with two ready papers in scope, conflicting locations, duplicate caption matches, or unusable model output contributes no page-derived answer. Existing text retrieval can still supply evidence.
