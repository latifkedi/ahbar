# Ahbar — Autonomous Daily Technical, Scientific & Strategic Dispatches

The project was created using AI.

**Ahbar** ([latifkedi.github.io/ahbar](https://latifkedi.github.io/ahbar/)) is a noise-free daily science, engineering, economics, and strategy broadsheet for researchers, engineers, and analysts. Every morning, it scans **102 primary sources** across 10 disciplines, deduplicates overlapping coverage, summarizes the selected items in Turkish and English when a language model is available, and publishes a zero-framework static web archive with Atom feeds. An optional Cloudflare Worker adds a passwordless email digest.

---

## I. Ten Disciplines (`I` – `X`) — 102 Sources

| Numeral | Slug | Area (EN / TR) | Sources | Flagship Coverage |
| :--- | :--- | :--- | :---: | :--- |
| **I** | `cs` | **Computer Science & Software** / *Bilgisayar Bilimi & Yazılım* | 14 | `arXiv CS`, `Hacker News`, `Show HN`, `GitHub Blog`, `Lobste.rs`, `Rust`, `Go`, `Jepsen`, `Martin Kleppmann`, `Stripe`, `Discord`, `Julia Evans`, `Mozilla Hacks` |
| **II** | `ai` | **AI & Machine Learning** / *Yapay Zekâ & Makine Öğrenmesi* | 14 | `Hugging Face Papers & Blog`, `Ollama`, `arXiv AI/ML/stat.ML`, `JMLR`, `BAIR`, `Lilian Weng`, `Simon Willison`, `The Gradient`, `Nature MI`, `DeepMind`, `OpenAI`, `Google Research` |
| **III** | `math` | **Mathematics & Formal Sciences** / *Matematik & Biçimsel Bilimler* | 8 | `arXiv Math`, `Quanta Math`, `Terence Tao`, `Lean/Mathlib`, `Timothy Gowers`, `Gil Kalai`, `AMS` |
| **IV** | `physics` | **Physics, Quantum & Space** / *Fizik, Kuantum & Uzay* | 11 | `arXiv quant-ph/cond-mat/hep-th/astro-ph`, `Quanta Physics`, `APS Physics`, `Nature Physics`, `Quantum Journal`, `Scott Aaronson`, `CERN Courier`, `Phys.org`, `Physics World`, `NASA` |
| **V** | `systems` | **Systems, Hardware & Applied Tech** / *Sistem, Donanım & Tüketici Teknolojisi* | 13 | `arXiv Systems`, `LWN.net`, `Project Zero`, `Trail of Bits`, `Chips and Cheese`, `Phoronix`, `Cloudflare`, `Brendan Gregg`, `Krebs`, `IEEE Spectrum`, `Ars Technica`, `MIT Tech Review`, `The Register` |
| **VI** | `bio` | **Biotech, Medicine & Materials** / *Biyoteknoloji, Tıp & Malzeme Bilimi* | 8 | `arXiv q-bio/mtrl-sci`, `Nature Computational Science`, `Nature Biotechnology`, `Quanta Biology`, `In the Pipeline`, `bioRxiv`, `eLife`, `STAT News` |
| **VII** | `crypto` | **Cryptography, Web3 & Protocols** / *Kriptografi, Web3 & Dağıtık Protokoller* | 8 | `IACR ePrint`, `arXiv cs.CR`, `Cryptography Engineering`, `ethresear.ch`, `Vitalik Buterin`, `a16z Crypto`, `Schneier on Security`, `Bitcoin Optech` |
| **VIII** | `econ` | **Economics, Markets & Quantitative Finance** / *Ekonomi, Finans & Makro Analiz* | 9 | `arXiv econ/q-fin`, `VoxEU / CEPR`, `BIS`, `ECB`, `NY Fed Liberty Street`, `PIIE`, `Mahfi Eğilmez`, `Marginal Revolution` |
| **IX** | `geopolitics` | **International Relations, Geopolitics & Strategy** / *Uluslararası İlişkiler, Jeopolitik & Strateji* | 9 | `Foreign Affairs`, `Atlantic Council`, `War on the Rocks`, `ECFR`, `SIPRI`, `Chatham House`, `Meduza EN`, `UIK Panorama`, `The Diplomat` |
| **X** | `philosophy` | **Philosophy of Science, Decision Theory & Cognition** / *Bilim Felsefesi, Karar Kuramı & Bilişsel Bilimler* | 8 | `arXiv cs.GT/nlin.AO/soc-ph`, `Stanford Encyclopedia of Philosophy`, `Aeon`, `Daily Nous`, `MIT Press Reader`, `Santa Fe Institute`, `Nautilus`, `Psyche` |

---

## II. Architecture

The repository is a **Rust workspace** paired with a **Cloudflare Edge Worker** and a **zero-framework static frontend**:

- **`crates/shared` (`ahbar-shared`)**: Canonical 10-area taxonomy (`Area`), tag normalization (`CANON_TAGS`), 102 source descriptors (`SOURCES`), data models, LaTeX-to-MathML sanitizer/compiler, sponsor/URL guardrails, and HMAC-SHA256 token signing.
- **`crates/engine` (`ahbar-engine`)**: Tokio async pipeline that ingests all 102 feeds in parallel, deduplicates cross-source items via 64-bit SimHash and title Jaccard similarity, summarizes items through a multi-provider LLM router (`FreeLlmRouter`, see below) with an extractive fallback, emits static site assets + Atom feeds + plain-text editions (`k/`), and dispatches daily email digests.
- **`crates/api` (`ahbar-api`)**: Local development HTTP server for testing subscription/API flows.
- **`worker/`**: Cloudflare Worker + D1 edge endpoints for passwordless subscription management, RFC 8058 one-click unsubscribe, custom filtered Atom feeds (`/feed/custom`), and a vote endpoint the site does not use at the moment.
- **Static Frontend (`index.html`, `boot.js`, `style.css`, `app.js`, `sw.js`)**:
  - **Zero frameworks, zero external CDNs, strict CSP (`default-src 'self'`)**: All formulas (`$...$`, `$$...$$`) compile to native HTML5 **MathML** without external JS libraries.
  - **Pre-rendered Home & Split Language Payloads**: Serves Turkish (`TR`) and English (`EN`) editions (`latest.tr.json` / `latest.en.json`), a zero-JS archival edition (`k/index.html`, `k/en/index.html`), Compare Tray (`?cmp=...`), Shareable Saved Shelf (`?s=...`), and Wayback Machine links.

### Summaries and language models

The engine tries the providers whose keys are configured and moves on when one fails:

| Provider | Setting | Note |
| :--- | :--- | :--- |
| Google Gemini | `GEMINI_API_KEY` | Main provider |
| Groq, Cerebras, OpenRouter, Mistral | `GROQ_API_KEY`, `CEREBRAS_API_KEY`, `OPENROUTER_API_KEY`, `MISTRAL_API_KEY` | Optional |
| FreeLLMAPI (self-hosted router) | `FREELLMAPI_URL`, `FREELLMAPI_KEY` | Optional |

GitHub Models is no longer available and is not a supported provider.

If no provider answers, the item is still published with `summary_quality: "extractive"`: its text is the opening of the source's own abstract. The site labels these items, shows no score or Problem/Method/Findings sections for them, and marks text that has no Turkish translation as English.

### Subscriptions

The email service runs only when the `data-api-url` attribute in `index.html` points at a deployed Worker. While it is empty, the site offers the Atom feeds instead of a sign-up form.

---

## III. Local Development & Verification

### Prerequisites
- Rust toolchain (`cargo`, `rustc`, `clippy`)
- Node.js 20+ for the Worker and interface tests (no packages to install)
- Optional for local static preview: Python 3 (or any static file server)

### 1. Run Workspace Tests & Lints
```bash
cargo test --workspace
cargo clippy --workspace -- -D warnings
node --test worker/ tests/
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
