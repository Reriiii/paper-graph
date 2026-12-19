# Prior evidence
See [routing study](../027-decision-reviewer/routing-study.md) and
[NVIDIA design](../../docs/nvidia-qa-design.md). The existing diagnostic has no
pre-rerank trace. Reusing legacy labels cannot reproduce older binaries.
The hosted [Parse API](https://build.nvidia.com/nvidia/nemotron-3.5-parse/apireference)
accepts one multipart document. [reqwest Form](https://docs.rs/reqwest/latest/reqwest/multipart/struct.Form.html)
is already present. The parser result is untrusted text.
