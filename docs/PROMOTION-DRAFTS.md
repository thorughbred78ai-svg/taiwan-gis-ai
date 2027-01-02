# Promotion drafts — NOT POSTED

Prepared 2027-01-02 for Frank to review and post personally.

## r/rust draft

Title: Taiwan GIS AI (MIT): 114 Taiwan GIS layers + local Ollama Q&A in
one Rust binary — data never leaves your machine

Body:
I built a local-first Rust (axum) service that connects 114 realtime
Taiwan GIS layers (weather, water, alerts, open data) to a local Ollama
model for Q&A, summaries and automatic reports. No cloud key, binds
127.0.0.1 by default, socket activation with idle exit, mimalloc.
Design rule: answers cite the actual layer data; when data is missing
the answer is "cannot judge" instead of a fabricated one. Dangerous
operations require explicit confirmation.
crates.io: https://crates.io/crates/taiwan-gis-ai
Repo: https://github.com/thorughbred78ai-svg/taiwan-gis-ai
Static demo (screenshot + synthetic sample):
https://thorughbred78ai-svg.github.io/flagship-demo.html#taiwan-gis-ai
