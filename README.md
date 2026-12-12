# Ahbar — Autonomous Daily Technical, Scientific & Strategic Dispatches

The project was created using AI.

**Ahbar** ([latifkedi.github.io/ahbar](https://latifkedi.github.io/ahbar/)) is a noise-free daily science, engineering, economics, and strategy broadsheet for researchers, engineers, and analysts. Every morning, it scans **106 primary sources** across 10 disciplines, deduplicates overlapping coverage, synthesizes bilingual (**TR + EN**) two-layer summaries, and publishes a zero-framework static web archive alongside a passwordless email digest.

---

## I. Ten Disciplines (`I` – `X`) — 106 Sources

| Numeral | Slug | Area (EN / TR) | Sources | Flagship Coverage |
| :--- | :--- | :--- | :---: | :--- |
| **I** | `cs` | **Computer Science & Software** / *Bilgisayar Bilimi & Yazılım* | 14 | `arXiv CS`, `Hacker News`, `Show HN`, `GitHub Blog`, `Lobste.rs`, `Rust`, `Go`, `Jepsen`, `Martin Kleppmann`, `Stripe`, `Discord`, `Julia Evans`, `Mozilla Hacks` |
| **II** | `ai` | **AI & Machine Learning** / *Yapay Zekâ & Makine Öğrenmesi* | 15 | `Hugging Face Papers & Blog`, `Ollama`, `arXiv AI/ML/stat.ML`, `JMLR`, `BAIR`, `Lilian Weng`, `Simon Willison`, `The Gradient`, `Nature MI`, `DeepMind`, `OpenAI`, `Google Research`, `Import AI` |
| **III** | `math` | **Mathematics & Formal Sciences** / *Matematik & Biçimsel Bilimler* | 8 | `arXiv Math`, `Quanta Math`, `Terence Tao`, `Lean/Mathlib`, `Timothy Gowers`, `Gil Kalai`, `AMS` |
| **IV** | `physics` | **Physics, Quantum & Space** / *Fizik, Kuantum & Uzay* | 11 | `arXiv quant-ph/cond-mat/hep-th/astro-ph`, `Quanta Physics`, `APS Physics`, `Nature Physics`, `Quantum Journal`, `Scott Aaronson`, `CERN Courier`, `Phys.org`, `Physics World`, `NASA` |
| **V** | `systems` | **Systems, Hardware & Applied Tech** / *Sistem, Donanım & Tüketici Teknolojisi* | 13 | `arXiv Systems`, `LWN.net`, `Project Zero`, `Trail of Bits`, `Chips and Cheese`, `Phoronix`, `Cloudflare`, `Brendan Gregg`, `Krebs`, `IEEE Spectrum`, `Ars Technica`, `MIT Tech Review`, `The Register` |
| **VI** | `bio` | **Biotech, Medicine & Materials** / *Biyoteknoloji, Tıp & Malzeme Bilimi* | 8 | `arXiv q-bio/mtrl-sci`, `Nature Computational Science`, `Nature Biotechnology`, `Quanta Biology`, `In the Pipeline`, `bioRxiv`, `eLife`, `STAT News` |
| **VII** | `crypto` | **Cryptography, Web3 & Protocols** / *Kriptografi, Web3 & Dağıtık Protokoller* | 8 | `IACR ePrint`, `arXiv cs.CR`, `Cryptography Engineering`, `ethresear.ch`, `Vitalik Buterin`, `a16z Crypto`, `Schneier on Security`, `Bitcoin Optech` |
| **VIII** | `econ` | **Economics, Markets & Quantitative Finance** / *Ekonomi, Finans & Makro Analiz* | 10 | `arXiv econ/q-fin`, `NBER`, `VoxEU / CEPR`, `BIS`, `ECB`, `NY Fed Liberty Street`, `PIIE`, `Mahfi Eğilmez`, `Marginal Revolution` |
| **IX** | `geopolitics` | **International Relations, Geopolitics & Strategy** / *Uluslararası İlişkiler, Jeopolitik & Strateji* | 10 | `Foreign Affairs`, `Atlantic Council`, `War on the Rocks`, `ECFR`, `SIPRI`, `Chatham House`, `Meduza EN`, `UIK Panorama`, `The Diplomat`, `Brookings` |
| **X** | `philosophy` | **Philosophy of Science, Decision Theory & Cognition** / *Bilim Felsefesi, Karar Kuramı & Bilişsel Bilimler* | 9 | `arXiv cs.GT/nlin.AO/soc-ph`, `Stanford Encyclopedia of Philosophy`, `Aeon`, `Daily Nous`, `MIT Press Reader`, `Santa Fe Institute`, `Bilim Akademisi — Sarkaç`, `Nautilus`, `Psyche` |

---

## II. Architecture

The repository is a **Rust workspace** paired with a **Cloudflare Edge Worker** and a **zero-framework static frontend**:

- **`crates/shared` (`ahbar-shared`)**: Canonical 10-area taxonomy (`Area`), tag normalization (`CANON_TAGS`), 106 source descriptors (`SOURCES`), data models, LaTeX-to-MathML sanitizer/compiler, sponsor/URL guardrails, and HMAC-SHA256 token signing.
- **`crates/engine` (`ahbar-engine`)**: Tokio async pipeline that ingests all 106 feeds in parallel, deduplicates cross-source items via 64-bit SimHash and title Jaccard similarity, produces bilingual Layer-1/Layer-2 summaries via a multi-provider free LLM router (`FreeLlmRouter`) with extractive fallback, emits static site assets + Atom feeds + plain-text editions (`k/`), and dispatches daily email digests.
- **`crates/api` (`ahbar-api`)**: Local development HTTP server for testing subscription/API flows.
- **`worker/`**: Cloudflare Worker + D1 edge endpoints for passwordless subscription management, RFC 8058 one-click unsubscribe, custom filtered Atom feeds (`/feed/custom`), and Signal/Noise voting.
- **Static Frontend (`index.html`, `boot.js`, `style.css`, `app.js`, `sw.js`)**:
  - **Zero frameworks, zero external CDNs, strict CSP (`default-src 'self'`)**: All formulas (`$...$`, `$$...$$`) compile to native HTML5 **MathML** without external JS libraries.
  - **Pre-rendered Home & Split Language Payloads**: Serves Turkish (`TR`) and English (`EN`) editions (`latest.tr.json` / `latest.en.json`), a zero-JS archival edition (`k/index.html`, `k/en/index.html`), Compare Tray (`?cmp=...`), Shareable Saved Shelf (`?s=...`), and Wayback Machine links.

---

## III. Local Development & Verification

### Prerequisites
- Rust toolchain (`cargo`, `rustc`, `clippy`)
- Optional for local static preview: Python 3 (or any static file server)

### 1. Run Workspace Tests & Lints
```bash
cargo test --workspace
cargo clippy --workspace -- -D warnings
```

### 2. Generate Today's Issue, Static Edition & Email Previews
```bash
cargo run -p ahbar-engine -- --root .
```

### 3. Preview Locally
```bash
python -m http.server 8080
```
Open `http://localhost:8080` in your browser.
