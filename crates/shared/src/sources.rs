use crate::models::Area;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SourceKind {
    ArxivApi,
    RssAtom,
    HackerNewsApi,
    HuggingFacePapersApi,
}

#[derive(Debug, Clone)]
pub struct SourceDescriptor {
    pub id: &'static str,
    pub name: &'static str,
    pub area: Area,
    pub kind: SourceKind,
    pub url: &'static str,
    pub authority_weight: f64,
    pub is_academic_paper: bool,
    pub default_tags: &'static [&'static str],
}

/// 90 verified primary scientific, mathematical, systems engineering, economic, geopolitical,
/// and philosophical sources balanced across the 10 areas of Ahbar.
pub const SOURCES: &[SourceDescriptor] = &[
    // =========================================================================
    // I. Computer Science & Software Engineering (12 sources)
    // =========================================================================
    SourceDescriptor {
        id: "arxiv-cs-pl-se",
        name: "arXiv CS (PL, SE, DB, DC, DS)",
        area: Area::Cs,
        kind: SourceKind::ArxivApi,
        url: "https://export.arxiv.org/api/query?search_query=cat:cs.PL+OR+cat:cs.SE+OR+cat:cs.DB+OR+cat:cs.DC+OR+cat:cs.DS&sortBy=submittedDate&sortOrder=descending&max_results=30",
        authority_weight: 8.9,
        is_academic_paper: true,
        default_tags: &["compilers", "distributed-systems"],
    },
    SourceDescriptor {
        id: "arxiv-cs-fl-lo",
        name: "arXiv CS (Formal Languages, Logic & Verification)",
        area: Area::Cs,
        kind: SourceKind::ArxivApi,
        url: "https://export.arxiv.org/api/query?search_query=cat:cs.FL+OR+cat:cs.LO+OR+cat:cs.SC&sortBy=submittedDate&sortOrder=descending&max_results=20",
        authority_weight: 8.8,
        is_academic_paper: true,
        default_tags: &["formal-proofs", "compilers"],
    },
    SourceDescriptor {
        id: "hacker-news-top",
        name: "Hacker News",
        area: Area::Cs,
        kind: SourceKind::HackerNewsApi,
        url: "https://hn.algolia.com/api/v1/search?tags=front_page&hitsPerPage=35",
        authority_weight: 8.2,
        is_academic_paper: false,
        default_tags: &["software-architecture", "open-source"],
    },
    SourceDescriptor {
        id: "hn-show",
        name: "Show HN (Trending Repos & Tools)",
        area: Area::Cs,
        kind: SourceKind::HackerNewsApi,
        // `search` ranks by all-time popularity and returned 2012-2021 posts every day;
        // `search_by_date` with a points floor returns this week's well-received Show HN.
        url: "https://hn.algolia.com/api/v1/search_by_date?tags=show_hn&numericFilters=points%3E%3D40&hitsPerPage=30",
        authority_weight: 8.5,
        is_academic_paper: false,
        default_tags: &["trending-repo", "open-source"],
    },
    SourceDescriptor {
        id: "github-blog",
        name: "GitHub Official Blog & Releases",
        area: Area::Cs,
        kind: SourceKind::RssAtom,
        url: "https://github.blog/feed/",
        authority_weight: 8.8,
        is_academic_paper: false,
        default_tags: &["open-source", "software-architecture"],
    },
    SourceDescriptor {
        id: "lobsters",
        name: "Lobste.rs",
        area: Area::Cs,
        kind: SourceKind::RssAtom,
        url: "https://lobste.rs/rss",
        authority_weight: 8.6,
        is_academic_paper: false,
        default_tags: &["rust", "compilers"],
    },
    SourceDescriptor {
        id: "rust-blog",
        name: "Rust Programming Language Blog",
        area: Area::Cs,
        kind: SourceKind::RssAtom,
        url: "https://blog.rust-lang.org/feed.xml",
        authority_weight: 9.0,
        is_academic_paper: false,
        default_tags: &["rust", "compilers"],
    },
    SourceDescriptor {
        id: "go-blog",
        name: "The Go Programming Language Blog",
        area: Area::Cs,
        kind: SourceKind::RssAtom,
        url: "https://go.dev/blog/feed.atom",
        authority_weight: 8.7,
        is_academic_paper: false,
        default_tags: &["compilers", "distributed-systems"],
    },
    SourceDescriptor {
        id: "jepsen-io",
        name: "Jepsen Distributed Systems Research",
        area: Area::Cs,
        kind: SourceKind::RssAtom,
        url: "https://jepsen.io/blog.rss",
        authority_weight: 9.4,
        is_academic_paper: false,
        default_tags: &["distributed-systems", "databases"],
    },
    SourceDescriptor {
        id: "kleppmann-blog",
        name: "Martin Kleppmann's Research Blog",
        area: Area::Cs,
        kind: SourceKind::RssAtom,
        url: "https://feeds.feedburner.com/martinkl?format=xml",
        authority_weight: 9.2,
        is_academic_paper: false,
        default_tags: &["distributed-systems", "databases"],
    },
    SourceDescriptor {
        id: "stripe-eng",
        name: "Stripe Engineering Blog",
        area: Area::Cs,
        kind: SourceKind::RssAtom,
        url: "https://stripe.com/blog/feed.rss",
        authority_weight: 8.8,
        is_academic_paper: false,
        default_tags: &["distributed-systems", "software-architecture"],
    },
    SourceDescriptor {
        id: "discord-eng",
        name: "Discord Systems & Database Engineering",
        area: Area::Cs,
        kind: SourceKind::RssAtom,
        url: "https://discord.com/blog/rss.xml",
        authority_weight: 8.7,
        is_academic_paper: false,
        default_tags: &["rust", "databases"],
    },

    // =========================================================================
    // II. AI & Machine Learning (13 sources)
    // =========================================================================
    SourceDescriptor {
        id: "hf-daily-papers",
        name: "Hugging Face Daily Papers",
        area: Area::Ai,
        kind: SourceKind::HuggingFacePapersApi,
        url: "https://huggingface.co/api/daily_papers",
        authority_weight: 9.4,
        is_academic_paper: true,
        default_tags: &["llm", "open-weights"],
    },
    SourceDescriptor {
        id: "hf-blog",
        name: "Hugging Face Engineering & Open Models Blog",
        area: Area::Ai,
        kind: SourceKind::RssAtom,
        url: "https://huggingface.co/blog/feed.xml",
        authority_weight: 9.2,
        is_academic_paper: false,
        default_tags: &["open-weights", "ai-models", "llm"],
    },
    SourceDescriptor {
        id: "ollama-blog",
        name: "Ollama Blog & Local Models",
        area: Area::Ai,
        kind: SourceKind::RssAtom,
        url: "https://ollama.com/blog/rss.xml",
        authority_weight: 9.0,
        is_academic_paper: false,
        default_tags: &["open-weights", "ai-models", "inference"],
    },
    SourceDescriptor {
        id: "arxiv-ai-ml",
        name: "arXiv AI & ML (cs.AI, cs.LG, cs.CL, cs.CV, cs.RO)",
        area: Area::Ai,
        kind: SourceKind::ArxivApi,
        url: "https://export.arxiv.org/api/query?search_query=cat:cs.AI+OR+cat:cs.LG+OR+cat:cs.CL+OR+cat:cs.CV+OR+cat:cs.RO&sortBy=submittedDate&sortOrder=descending&max_results=35",
        authority_weight: 9.0,
        is_academic_paper: true,
        default_tags: &["llm", "ml-theory"],
    },
    SourceDescriptor {
        id: "arxiv-stat-ml",
        name: "arXiv Statistical Machine Learning (stat.ML)",
        area: Area::Ai,
        kind: SourceKind::ArxivApi,
        url: "https://export.arxiv.org/api/query?search_query=cat:stat.ML&sortBy=submittedDate&sortOrder=descending&max_results=25",
        authority_weight: 9.1,
        is_academic_paper: true,
        default_tags: &["ml-theory", "probability-stats"],
    },
    SourceDescriptor {
        id: "jmlr-papers",
        name: "Journal of Machine Learning Research (JMLR)",
        area: Area::Ai,
        kind: SourceKind::RssAtom,
        url: "https://www.jmlr.org/jmlr.xml",
        authority_weight: 9.5,
        is_academic_paper: true,
        default_tags: &["ml-theory", "reinforcement-learning"],
    },
    SourceDescriptor {
        id: "bair-blog",
        name: "Berkeley AI Research (BAIR)",
        area: Area::Ai,
        kind: SourceKind::RssAtom,
        url: "https://bair.berkeley.edu/blog/feed.xml",
        authority_weight: 9.2,
        is_academic_paper: false,
        default_tags: &["robotics", "reinforcement-learning"],
    },
    SourceDescriptor {
        id: "lilian-weng",
        name: "Lilian Weng (Lil'Log)",
        area: Area::Ai,
        kind: SourceKind::RssAtom,
        url: "https://lilianweng.github.io/index.xml",
        authority_weight: 9.3,
        is_academic_paper: false,
        default_tags: &["llm", "agents"],
    },
    SourceDescriptor {
        id: "simon-willison",
        name: "Simon Willison's Weblog",
        area: Area::Ai,
        kind: SourceKind::RssAtom,
        url: "https://simonwillison.net/atom/entries/",
        authority_weight: 8.7,
        is_academic_paper: false,
        default_tags: &["llm", "agents"],
    },
    SourceDescriptor {
        id: "the-gradient",
        name: "The Gradient (AI Research & Perspectives)",
        area: Area::Ai,
        kind: SourceKind::RssAtom,
        url: "https://thegradient.pub/rss/",
        authority_weight: 9.0,
        is_academic_paper: false,
        default_tags: &["ml-theory", "llm", "ai-ethics"],
    },
    SourceDescriptor {
        id: "nature-mach-intell",
        name: "Nature Machine Intelligence",
        area: Area::Ai,
        kind: SourceKind::RssAtom,
        url: "https://www.nature.com/natmachintell.rss",
        authority_weight: 9.3,
        is_academic_paper: true,
        default_tags: &["ml-theory", "computer-vision"],
    },
    SourceDescriptor {
        id: "deepmind-blog",
        name: "Google DeepMind Research Blog",
        area: Area::Ai,
        kind: SourceKind::RssAtom,
        url: "https://deepmind.google/blog/rss.xml",
        authority_weight: 9.3,
        is_academic_paper: false,
        default_tags: &["llm", "reinforcement-learning"],
    },
    SourceDescriptor {
        id: "openai-research",
        name: "OpenAI Research & Systems",
        area: Area::Ai,
        kind: SourceKind::RssAtom,
        url: "https://openai.com/news/rss.xml",
        authority_weight: 9.1,
        is_academic_paper: false,
        default_tags: &["llm", "agents"],
    },

    // =========================================================================
    // III. Mathematics & Formal Sciences (8 sources)
    // =========================================================================
    SourceDescriptor {
        id: "arxiv-math-pure",
        name: "arXiv Mathematics (NT, CO, AG, LO, AT, GR)",
        area: Area::Math,
        kind: SourceKind::ArxivApi,
        url: "https://export.arxiv.org/api/query?search_query=cat:math.NT+OR+cat:math.CO+OR+cat:math.AG+OR+cat:math.LO+OR+cat:math.AT+OR+cat:math.GR&sortBy=submittedDate&sortOrder=descending&max_results=30",
        authority_weight: 9.3,
        is_academic_paper: true,
        default_tags: &["number-theory", "combinatorics"],
    },
    SourceDescriptor {
        id: "arxiv-math-applied",
        name: "arXiv Analysis, PDEs & Probability (AP, PR, NA, OC)",
        area: Area::Math,
        kind: SourceKind::ArxivApi,
        url: "https://export.arxiv.org/api/query?search_query=cat:math.AP+OR+cat:math.PR+OR+cat:math.NA+OR+cat:math.OC+OR+cat:math.DS&sortBy=submittedDate&sortOrder=descending&max_results=25",
        authority_weight: 9.1,
        is_academic_paper: true,
        default_tags: &["analysis-pde", "probability-stats"],
    },
    SourceDescriptor {
        id: "quanta-math",
        name: "Quanta Magazine (Mathematics)",
        area: Area::Math,
        kind: SourceKind::RssAtom,
        url: "https://www.quantamagazine.org/mathematics/feed/",
        authority_weight: 9.4,
        is_academic_paper: false,
        default_tags: &["number-theory", "combinatorics"],
    },
    SourceDescriptor {
        id: "terence-tao",
        name: "What's New (Terence Tao)",
        area: Area::Math,
        kind: SourceKind::RssAtom,
        url: "https://terrytao.wordpress.com/feed/",
        authority_weight: 9.7,
        is_academic_paper: false,
        default_tags: &["analysis-pde", "formal-proofs"],
    },
    SourceDescriptor {
        id: "lean-community",
        name: "Lean Prover Community & Mathlib Blog",
        area: Area::Math,
        kind: SourceKind::RssAtom,
        url: "https://leanprover-community.github.io/blog/rss.xml",
        authority_weight: 9.2,
        is_academic_paper: false,
        default_tags: &["formal-proofs", "algebra-geometry"],
    },
    SourceDescriptor {
        id: "tim-gowers",
        name: "Gowers's Weblog (Timothy Gowers)",
        area: Area::Math,
        kind: SourceKind::RssAtom,
        url: "https://gowers.wordpress.com/feed/",
        authority_weight: 9.4,
        is_academic_paper: false,
        default_tags: &["combinatorics", "formal-proofs"],
    },
    SourceDescriptor {
        id: "gil-kalai",
        name: "Combinatorics and More (Gil Kalai)",
        area: Area::Math,
        kind: SourceKind::RssAtom,
        url: "https://gilkalai.wordpress.com/feed/",
        authority_weight: 9.0,
        is_academic_paper: false,
        default_tags: &["combinatorics", "quantum-computing"],
    },
    SourceDescriptor {
        id: "ams-math",
        name: "American Mathematical Society (AMS News & Research)",
        area: Area::Math,
        kind: SourceKind::RssAtom,
        url: "https://www.ams.org/cgi-bin/content/news_items.cgi?rss=1",
        authority_weight: 9.1,
        is_academic_paper: false,
        default_tags: &["number-theory", "algebra-geometry"],
    },

    // =========================================================================
    // IV. Physics, Quantum & Space (9 sources)
    // =========================================================================
    SourceDescriptor {
        id: "arxiv-physics-quantum",
        name: "arXiv Quantum & Condensed Matter (quant-ph, cond-mat)",
        area: Area::Physics,
        kind: SourceKind::ArxivApi,
        url: "https://export.arxiv.org/api/query?search_query=cat:quant-ph+OR+cat:cond-mat.supr-con+OR+cat:cond-mat.mes-hall+OR+cat:cond-mat.str-el&sortBy=submittedDate&sortOrder=descending&max_results=30",
        authority_weight: 9.2,
        is_academic_paper: true,
        default_tags: &["quantum-computing", "condensed-matter"],
    },
    SourceDescriptor {
        id: "arxiv-physics-hep-astro",
        name: "arXiv High-Energy, Astrophysics & Optics (hep-th, astro-ph, optics)",
        area: Area::Physics,
        kind: SourceKind::ArxivApi,
        url: "https://export.arxiv.org/api/query?search_query=cat:hep-th+OR+cat:gr-qc+OR+cat:astro-ph.CO+OR+cat:astro-ph.HE+OR+cat:physics.optics&sortBy=submittedDate&sortOrder=descending&max_results=25",
        authority_weight: 9.1,
        is_academic_paper: true,
        default_tags: &["high-energy", "astrophysics"],
    },
    SourceDescriptor {
        id: "quanta-physics",
        name: "Quanta Magazine (Physics)",
        area: Area::Physics,
        kind: SourceKind::RssAtom,
        url: "https://www.quantamagazine.org/physics/feed/",
        authority_weight: 9.3,
        is_academic_paper: false,
        default_tags: &["quantum-physics", "high-energy"],
    },
    SourceDescriptor {
        id: "aps-physics",
        name: "APS Physics Magazine",
        area: Area::Physics,
        kind: SourceKind::RssAtom,
        url: "https://feeds.aps.org/rss/recent/physics.xml",
        authority_weight: 9.2,
        is_academic_paper: false,
        default_tags: &["quantum-physics", "condensed-matter"],
    },
    SourceDescriptor {
        id: "nature-physics",
        name: "Nature Physics",
        area: Area::Physics,
        kind: SourceKind::RssAtom,
        url: "https://www.nature.com/nphys.rss",
        authority_weight: 9.4,
        is_academic_paper: true,
        default_tags: &["quantum-physics", "optics-photonics"],
    },
    SourceDescriptor {
        id: "quantum-journal",
        name: "Quantum — The Open Journal for Quantum Science",
        area: Area::Physics,
        kind: SourceKind::RssAtom,
        url: "https://quantum-journal.org/feed/",
        authority_weight: 9.3,
        is_academic_paper: true,
        default_tags: &["quantum-computing", "quantum-physics"],
    },
    SourceDescriptor {
        id: "scott-aaronson",
        name: "Shtetl-Optimized (Scott Aaronson)",
        area: Area::Physics,
        kind: SourceKind::RssAtom,
        url: "https://scottaaronson.blog/?feed=rss2",
        authority_weight: 9.3,
        is_academic_paper: false,
        default_tags: &["quantum-computing", "algorithms"],
    },
    SourceDescriptor {
        id: "cern-news",
        name: "CERN Courier (High-Energy Physics & Accelerators)",
        area: Area::Physics,
        kind: SourceKind::RssAtom,
        url: "https://cerncourier.com/feed/",
        authority_weight: 9.1,
        is_academic_paper: false,
        default_tags: &["high-energy", "quantum-physics"],
    },
    SourceDescriptor {
        id: "phys-org-quantum",
        name: "Phys.org (Quantum & Condensed Matter)",
        area: Area::Physics,
        kind: SourceKind::RssAtom,
        url: "https://phys.org/rss-feed/physics-news/quantum-physics/",
        authority_weight: 8.7,
        is_academic_paper: false,
        default_tags: &["quantum-physics", "condensed-matter"],
    },

    // =========================================================================
    // V. Systems, Hardware, Applied Tech & Security (12 sources)
    // =========================================================================
    SourceDescriptor {
        id: "arstechnica-tech",
        name: "Ars Technica (Applied Tech & Hardware)",
        area: Area::Systems,
        kind: SourceKind::RssAtom,
        url: "https://feeds.arstechnica.com/arstechnica/technology-lab",
        authority_weight: 8.7,
        is_academic_paper: false,
        default_tags: &["consumer-tech", "hardware", "semiconductors"],
    },
    SourceDescriptor {
        id: "mit-tech-review",
        name: "MIT Technology Review",
        area: Area::Systems,
        kind: SourceKind::RssAtom,
        url: "https://www.technologyreview.com/feed/",
        authority_weight: 8.9,
        is_academic_paper: false,
        default_tags: &["consumer-tech", "hardware"],
    },
    SourceDescriptor {
        id: "arxiv-systems-arch",
        name: "arXiv Systems & Architecture (cs.OS, cs.AR, cs.NI, cs.PF)",
        area: Area::Systems,
        kind: SourceKind::ArxivApi,
        url: "https://export.arxiv.org/api/query?search_query=cat:cs.OS+OR+cat:cs.AR+OR+cat:cs.NI+OR+cat:cs.PF&sortBy=submittedDate&sortOrder=descending&max_results=25",
        authority_weight: 8.9,
        is_academic_paper: true,
        default_tags: &["computer-architecture", "kernel-os"],
    },
    SourceDescriptor {
        id: "lwn-net",
        name: "LWN.net (Linux & Kernel Engineering)",
        area: Area::Systems,
        kind: SourceKind::RssAtom,
        url: "https://lwn.net/headlines/rss",
        authority_weight: 9.2,
        is_academic_paper: false,
        default_tags: &["kernel-os", "performance"],
    },
    SourceDescriptor {
        id: "project-zero",
        name: "Google Project Zero",
        area: Area::Systems,
        kind: SourceKind::RssAtom,
        url: "https://googleprojectzero.blogspot.com/feeds/posts/default?alt=rss",
        authority_weight: 9.5,
        is_academic_paper: false,
        default_tags: &["infosec", "kernel-os"],
    },
    SourceDescriptor {
        id: "trail-of-bits",
        name: "Trail of Bits Security Research",
        area: Area::Systems,
        kind: SourceKind::RssAtom,
        url: "https://blog.trailofbits.com/feed/",
        authority_weight: 9.1,
        is_academic_paper: false,
        default_tags: &["infosec", "cryptography"],
    },
    SourceDescriptor {
        id: "chips-and-cheese",
        name: "Chips and Cheese (Microarchitecture Deep-Dives)",
        area: Area::Systems,
        kind: SourceKind::RssAtom,
        url: "https://chipsandcheese.com/feed/",
        authority_weight: 9.1,
        is_academic_paper: false,
        default_tags: &["computer-architecture", "semiconductors"],
    },
    SourceDescriptor {
        id: "phoronix",
        name: "Phoronix (Linux Hardware & Compilers)",
        area: Area::Systems,
        kind: SourceKind::RssAtom,
        url: "https://www.phoronix.com/rss.php",
        authority_weight: 8.5,
        is_academic_paper: false,
        default_tags: &["kernel-os", "semiconductors"],
    },
    SourceDescriptor {
        id: "cloudflare-blog",
        name: "Cloudflare Systems & Network Engineering",
        area: Area::Systems,
        kind: SourceKind::RssAtom,
        url: "https://blog.cloudflare.com/rss/",
        authority_weight: 8.8,
        is_academic_paper: false,
        default_tags: &["networking", "performance"],
    },
    SourceDescriptor {
        id: "brendan-gregg",
        name: "Brendan Gregg (Systems Performance & eBPF)",
        area: Area::Systems,
        kind: SourceKind::RssAtom,
        url: "https://www.brendangregg.com/blog/rss.xml",
        authority_weight: 9.3,
        is_academic_paper: false,
        default_tags: &["kernel-os", "performance"],
    },
    SourceDescriptor {
        id: "krebs-security",
        name: "Krebs on Security",
        area: Area::Systems,
        kind: SourceKind::RssAtom,
        url: "https://krebsonsecurity.com/feed/",
        authority_weight: 8.8,
        is_academic_paper: false,
        default_tags: &["infosec", "networking"],
    },
    SourceDescriptor {
        id: "ieee-spectrum",
        name: "IEEE Spectrum (Semiconductors & Hardware)",
        area: Area::Systems,
        kind: SourceKind::RssAtom,
        url: "https://spectrum.ieee.org/feeds/feed.rss",
        authority_weight: 8.9,
        is_academic_paper: false,
        default_tags: &["semiconductors", "computer-architecture"],
    },

    // =========================================================================
    // VI. Biotech, Medicine & Materials (6 sources)
    // =========================================================================
    SourceDescriptor {
        id: "arxiv-qbio",
        name: "arXiv Quantitative Biology & Materials (q-bio, mtrl-sci)",
        area: Area::Bio,
        kind: SourceKind::ArxivApi,
        url: "https://export.arxiv.org/api/query?search_query=cat:q-bio.QM+OR+cat:q-bio.GN+OR+cat:q-bio.NC+OR+cat:q-bio.BM+OR+cat:cond-mat.mtrl-sci&sortBy=submittedDate&sortOrder=descending&max_results=25",
        authority_weight: 9.0,
        is_academic_paper: true,
        default_tags: &["bioinformatics", "genomics-proteins"],
    },
    SourceDescriptor {
        id: "nature-bt-comp",
        name: "Nature Computational Science",
        area: Area::Bio,
        kind: SourceKind::RssAtom,
        url: "https://www.nature.com/natcomputsci.rss",
        authority_weight: 9.4,
        is_academic_paper: true,
        default_tags: &["bioinformatics", "materials-science"],
    },
    SourceDescriptor {
        id: "nature-biotech",
        name: "Nature Biotechnology",
        area: Area::Bio,
        kind: SourceKind::RssAtom,
        url: "https://www.nature.com/nbt.rss",
        authority_weight: 9.4,
        is_academic_paper: true,
        default_tags: &["genomics-proteins", "bioinformatics"],
    },
    SourceDescriptor {
        id: "quanta-biology",
        name: "Quanta Magazine (Biology & Neuroscience)",
        area: Area::Bio,
        kind: SourceKind::RssAtom,
        url: "https://www.quantamagazine.org/biology/feed/",
        authority_weight: 9.2,
        is_academic_paper: false,
        default_tags: &["neuroscience", "genomics-proteins"],
    },
    SourceDescriptor {
        id: "in-the-pipeline",
        name: "In the Pipeline (Derek Lowe — Drug Discovery & Chemistry)",
        area: Area::Bio,
        kind: SourceKind::RssAtom,
        url: "https://www.science.org/blogs/pipeline/feed",
        authority_weight: 9.2,
        is_academic_paper: false,
        default_tags: &["genomics-proteins", "materials-science"],
    },
    SourceDescriptor {
        id: "biorxiv-bioinfo",
        name: "bioRxiv Bioinformatics Preprints",
        area: Area::Bio,
        kind: SourceKind::RssAtom,
        url: "https://connect.biorxiv.org/biorxiv_xml.php?subject=bioinformatics",
        authority_weight: 9.0,
        is_academic_paper: true,
        default_tags: &["bioinformatics", "genomics-proteins"],
    },

    // =========================================================================
    // VII. Cryptography, Web3 & Protocols (6 sources)
    // =========================================================================
    SourceDescriptor {
        id: "iacr-eprint",
        name: "IACR Cryptology ePrint Archive",
        area: Area::Crypto,
        kind: SourceKind::RssAtom,
        url: "https://eprint.iacr.org/rss/rss.xml",
        authority_weight: 9.6,
        is_academic_paper: true,
        default_tags: &["cryptography", "zkp"],
    },
    SourceDescriptor {
        id: "arxiv-crypto",
        name: "arXiv Cryptography & Security (cs.CR)",
        area: Area::Crypto,
        kind: SourceKind::ArxivApi,
        url: "https://export.arxiv.org/api/query?search_query=cat:cs.CR&sortBy=submittedDate&sortOrder=descending&max_results=25",
        authority_weight: 9.0,
        is_academic_paper: true,
        default_tags: &["cryptography", "zkp"],
    },
    SourceDescriptor {
        id: "cryptography-engineering",
        name: "Cryptography Engineering (Matthew Green)",
        area: Area::Crypto,
        kind: SourceKind::RssAtom,
        url: "https://blog.cryptographyengineering.com/feed/",
        authority_weight: 9.3,
        is_academic_paper: false,
        default_tags: &["cryptography", "post-quantum"],
    },
    SourceDescriptor {
        id: "ethresearch",
        name: "Ethereum Research (ethresear.ch)",
        area: Area::Crypto,
        kind: SourceKind::RssAtom,
        url: "https://ethresear.ch/latest.rss",
        authority_weight: 8.8,
        is_academic_paper: false,
        default_tags: &["zkp", "consensus"],
    },
    SourceDescriptor {
        id: "vitalik-blog",
        name: "Vitalik Buterin's Blog",
        area: Area::Crypto,
        kind: SourceKind::RssAtom,
        url: "https://vitalik.eth.limo/feed.xml",
        authority_weight: 9.3,
        is_academic_paper: false,
        default_tags: &["zkp", "consensus"],
    },
    SourceDescriptor {
        id: "a16z-crypto-research",
        name: "a16z Crypto Research (SNARKs & Consensus)",
        area: Area::Crypto,
        kind: SourceKind::RssAtom,
        url: "https://a16zcrypto.com/feed/",
        authority_weight: 8.7,
        is_academic_paper: false,
        default_tags: &["zkp", "consensus"],
    },

    // =========================================================================
    // VIII. Economics, Markets & Quantitative Finance (9 sources — Global + TR)
    // =========================================================================
    SourceDescriptor {
        id: "arxiv-econ",
        name: "arXiv Economics (econ.EM, econ.GN, econ.TH)",
        area: Area::Econ,
        kind: SourceKind::ArxivApi,
        url: "https://export.arxiv.org/api/query?search_query=cat:econ.EM+OR+cat:econ.GN+OR+cat:econ.TH&sortBy=submittedDate&sortOrder=descending&max_results=25",
        authority_weight: 9.3,
        is_academic_paper: true,
        default_tags: &["econometrics", "macroeconomics"],
    },
    SourceDescriptor {
        id: "arxiv-qfin",
        name: "arXiv Quantitative Finance (q-fin.ST, q-fin.MF, q-fin.TR, q-fin.EC)",
        area: Area::Econ,
        kind: SourceKind::ArxivApi,
        url: "https://export.arxiv.org/api/query?search_query=cat:q-fin.ST+OR+cat:q-fin.MF+OR+cat:q-fin.TR+OR+cat:q-fin.CP+OR+cat:q-fin.EC&sortBy=submittedDate&sortOrder=descending&max_results=25",
        authority_weight: 9.2,
        is_academic_paper: true,
        default_tags: &["quant-finance", "market-design"],
    },
    SourceDescriptor {
        id: "nber-working-papers",
        name: "NBER Working Papers (National Bureau of Economic Research)",
        area: Area::Econ,
        kind: SourceKind::RssAtom,
        url: "https://back.nber.org/rss/new.xml",
        authority_weight: 9.6,
        is_academic_paper: true,
        default_tags: &["macroeconomics", "econometrics"],
    },
    SourceDescriptor {
        id: "voxeu-cepr",
        name: "VoxEU / CEPR Economic Policy Research",
        area: Area::Econ,
        kind: SourceKind::RssAtom,
        url: "https://cepr.org/rss/vox-content",
        authority_weight: 9.3,
        is_academic_paper: false,
        default_tags: &["macroeconomics", "monetary-policy"],
    },
    SourceDescriptor {
        id: "bis-research",
        name: "Bank for International Settlements (BIS Research)",
        area: Area::Econ,
        kind: SourceKind::RssAtom,
        url: "https://www.bis.org/doclist/bis_fsi_publs.rss",
        authority_weight: 9.4,
        is_academic_paper: true,
        default_tags: &["monetary-policy", "quant-finance"],
    },
    SourceDescriptor {
        id: "ecb-publications",
        name: "European Central Bank (ECB Research & Publications)",
        area: Area::Econ,
        kind: SourceKind::RssAtom,
        url: "https://www.ecb.europa.eu/rss/pub.html",
        authority_weight: 9.3,
        is_academic_paper: false,
        default_tags: &["monetary-policy", "macroeconomics"],
    },
    SourceDescriptor {
        id: "fed-liberty-street",
        name: "Federal Reserve Bank of New York — Liberty Street Economics",
        area: Area::Econ,
        kind: SourceKind::RssAtom,
        url: "https://libertystreeteconomics.newyorkfed.org/feed/",
        authority_weight: 9.2,
        is_academic_paper: false,
        default_tags: &["monetary-policy", "macroeconomics", "quant-finance"],
    },
    SourceDescriptor {
        id: "piie-econ",
        name: "Peterson Institute for International Economics (PIIE)",
        area: Area::Econ,
        kind: SourceKind::RssAtom,
        url: "https://www.piie.com/rss/update.xml",
        authority_weight: 9.1,
        is_academic_paper: false,
        default_tags: &["trade-industry", "monetary-policy"],
    },
    SourceDescriptor {
        id: "mahfi-egilmez",
        name: "Mahfi Eğilmez — Kendime Yazılar (TR Makroekonomi)",
        area: Area::Econ,
        kind: SourceKind::RssAtom,
        url: "https://www.mahfiegilmez.com/feeds/posts/default?alt=rss",
        authority_weight: 9.0,
        is_academic_paper: false,
        default_tags: &["macroeconomics", "monetary-policy"],
    },

    // =========================================================================
    // IX. International Relations, Geopolitics & Strategy (8 sources — Global + TR)
    // =========================================================================
    SourceDescriptor {
        id: "foreign-affairs",
        name: "Foreign Affairs",
        area: Area::Geopolitics,
        kind: SourceKind::RssAtom,
        url: "https://www.foreignaffairs.com/rss.xml",
        authority_weight: 9.4,
        is_academic_paper: false,
        default_tags: &["geopolitics", "defense-strategy"],
    },
    SourceDescriptor {
        id: "atlantic-council",
        name: "Atlantic Council (Geopolitics, Statecraft & Tech Strategy)",
        area: Area::Geopolitics,
        kind: SourceKind::RssAtom,
        url: "https://www.atlanticcouncil.org/feed/",
        authority_weight: 9.1,
        is_academic_paper: false,
        default_tags: &["geopolitics", "defense-strategy", "tech-policy"],
    },
    SourceDescriptor {
        id: "war-on-the-rocks",
        name: "War on the Rocks (Defense & Grand Strategy)",
        area: Area::Geopolitics,
        kind: SourceKind::RssAtom,
        url: "https://warontherocks.com/feed/",
        authority_weight: 9.0,
        is_academic_paper: false,
        default_tags: &["defense-strategy", "geopolitics"],
    },
    SourceDescriptor {
        id: "ecfr-eu",
        name: "European Council on Foreign Relations (ECFR)",
        area: Area::Geopolitics,
        kind: SourceKind::RssAtom,
        url: "https://ecfr.eu/feed/",
        authority_weight: 9.0,
        is_academic_paper: false,
        default_tags: &["geopolitics", "energy-security"],
    },
    SourceDescriptor {
        id: "sipri-research",
        name: "SIPRI (Stockholm International Peace Research Institute)",
        area: Area::Geopolitics,
        kind: SourceKind::RssAtom,
        url: "https://www.sipri.org/rss/combined.xml",
        authority_weight: 9.3,
        is_academic_paper: false,
        default_tags: &["defense-strategy", "international-law"],
    },
    SourceDescriptor {
        id: "chatham-house",
        name: "Chatham House (International Affairs & Strategy)",
        area: Area::Geopolitics,
        kind: SourceKind::RssAtom,
        url: "https://www.chathamhouse.org/path/whatsnew.xml",
        authority_weight: 9.2,
        is_academic_paper: false,
        default_tags: &["geopolitics", "tech-policy", "energy-security"],
    },
    SourceDescriptor {
        id: "meduza-en",
        name: "Meduza English (Eurasia & Geopolitics)",
        area: Area::Geopolitics,
        kind: SourceKind::RssAtom,
        url: "https://meduza.io/rss/en/all",
        authority_weight: 8.6,
        is_academic_paper: false,
        default_tags: &["geopolitics", "energy-security"],
    },
    SourceDescriptor {
        id: "uik-panorama",
        name: "UIK Panorama (Uluslararası İlişkiler Konseyi — TR)",
        area: Area::Geopolitics,
        kind: SourceKind::RssAtom,
        url: "https://www.uikpanorama.com/feed/",
        authority_weight: 8.9,
        is_academic_paper: false,
        default_tags: &["geopolitics", "defense-strategy"],
    },

    // =========================================================================
    // X. Philosophy of Science, Decision Theory & Cognition (7 sources)
    // =========================================================================
    SourceDescriptor {
        id: "arxiv-gt-complex",
        name: "arXiv Game Theory, Complex Systems & Soc-Phys (cs.GT, nlin.AO, physics.soc-ph)",
        area: Area::Philosophy,
        kind: SourceKind::ArxivApi,
        url: "https://export.arxiv.org/api/query?search_query=cat:cs.GT+OR+cat:nlin.AO+OR+cat:physics.soc-ph+OR+cat:physics.hist-ph&sortBy=submittedDate&sortOrder=descending&max_results=25",
        authority_weight: 9.2,
        is_academic_paper: true,
        default_tags: &["decision-theory", "complex-systems"],
    },
    SourceDescriptor {
        id: "stanford-encyclopedia",
        name: "Stanford Encyclopedia of Philosophy (SEP)",
        area: Area::Philosophy,
        kind: SourceKind::RssAtom,
        url: "https://plato.stanford.edu/rss/sep.xml",
        authority_weight: 9.6,
        is_academic_paper: true,
        default_tags: &["philosophy-of-science", "epistemology"],
    },
    SourceDescriptor {
        id: "aeon-essays",
        name: "Aeon (Philosophy, Science & Cognitive Essays)",
        area: Area::Philosophy,
        kind: SourceKind::RssAtom,
        url: "https://aeon.co/feed.rss",
        authority_weight: 9.0,
        is_academic_paper: false,
        default_tags: &["philosophy-of-science", "cognitive-science"],
    },
    SourceDescriptor {
        id: "daily-nous",
        name: "Daily Nous (Philosophy Research & Epistemology)",
        area: Area::Philosophy,
        kind: SourceKind::RssAtom,
        url: "https://dailynous.com/feed/",
        authority_weight: 8.8,
        is_academic_paper: false,
        default_tags: &["epistemology", "ai-ethics"],
    },
    SourceDescriptor {
        id: "mit-press-reader",
        name: "The MIT Press Reader (Science, Epistemology & Systems)",
        area: Area::Philosophy,
        kind: SourceKind::RssAtom,
        url: "https://thereader.mitpress.mit.edu/feed/",
        authority_weight: 8.9,
        is_academic_paper: false,
        default_tags: &["cognitive-science", "philosophy-of-science"],
    },
    SourceDescriptor {
        id: "santa-fe-institute",
        name: "Santa Fe Institute (Complexity & Adaptive Systems)",
        area: Area::Philosophy,
        kind: SourceKind::RssAtom,
        url: "https://www.santafe.edu/news-center/feed/",
        authority_weight: 9.3,
        is_academic_paper: false,
        default_tags: &["complex-systems", "decision-theory"],
    },
    SourceDescriptor {
        id: "sarkac-bilim",
        name: "Bilim Akademisi — Sarkaç",
        area: Area::Philosophy,
        kind: SourceKind::RssAtom,
        url: "https://sarkac.org/feed/",
        authority_weight: 9.1,
        is_academic_paper: false,
        default_tags: &["philosophy-of-science", "cognitive-science"],
    },    // 12.12.2026: diversification — one more voice per field so no single feed dominates.
    SourceDescriptor {
        id: "jvns-blog",
        name: "Julia Evans (jvns.ca)",
        area: Area::Cs,
        kind: SourceKind::RssAtom,
        url: "https://jvns.ca/atom.xml",
        authority_weight: 8.0,
        is_academic_paper: false,
        default_tags: &["software-architecture", "networking"],
    },
    SourceDescriptor {
        id: "mozilla-hacks",
        name: "Mozilla Hacks",
        area: Area::Cs,
        kind: SourceKind::RssAtom,
        url: "https://hacks.mozilla.org/feed/",
        authority_weight: 8.0,
        is_academic_paper: false,
        default_tags: &["open-source", "software-architecture"],
    },
    SourceDescriptor {
        id: "google-research-blog",
        name: "Google Research Blog",
        area: Area::Ai,
        kind: SourceKind::RssAtom,
        url: "https://research.google/blog/rss/",
        authority_weight: 8.6,
        is_academic_paper: false,
        default_tags: &["ml-theory", "llm"],
    },
    SourceDescriptor {
        id: "import-ai",
        name: "Import AI (Jack Clark)",
        area: Area::Ai,
        kind: SourceKind::RssAtom,
        url: "https://importai.substack.com/feed",
        authority_weight: 8.2,
        is_academic_paper: false,
        default_tags: &["llm", "agents"],
    },
    SourceDescriptor {
        id: "physics-world",
        name: "Physics World (IOP)",
        area: Area::Physics,
        kind: SourceKind::RssAtom,
        url: "https://physicsworld.com/feed/",
        authority_weight: 8.4,
        is_academic_paper: false,
        default_tags: &["quantum-physics", "astrophysics"],
    },
    SourceDescriptor {
        id: "nasa-news",
        name: "NASA News Releases",
        area: Area::Physics,
        kind: SourceKind::RssAtom,
        url: "https://www.nasa.gov/news-release/feed/",
        authority_weight: 8.5,
        is_academic_paper: false,
        default_tags: &["astrophysics", "high-energy"],
    },
    SourceDescriptor {
        id: "the-register",
        name: "The Register",
        area: Area::Systems,
        kind: SourceKind::RssAtom,
        url: "https://www.theregister.com/headlines.atom",
        authority_weight: 7.6,
        is_academic_paper: false,
        default_tags: &["infosec", "hardware"],
    },
    SourceDescriptor {
        id: "elife-recent",
        name: "eLife (latest research)",
        area: Area::Bio,
        kind: SourceKind::RssAtom,
        url: "https://elifesciences.org/rss/recent.xml",
        authority_weight: 8.7,
        is_academic_paper: true,
        default_tags: &["neuroscience", "genomics-proteins"],
    },
    SourceDescriptor {
        id: "stat-news",
        name: "STAT News",
        area: Area::Bio,
        kind: SourceKind::RssAtom,
        url: "https://www.statnews.com/feed/",
        authority_weight: 8.0,
        is_academic_paper: false,
        default_tags: &["genomics-proteins", "bioinformatics"],
    },
    SourceDescriptor {
        id: "schneier-security",
        name: "Schneier on Security",
        area: Area::Crypto,
        kind: SourceKind::RssAtom,
        url: "https://www.schneier.com/feed/atom/",
        authority_weight: 8.8,
        is_academic_paper: false,
        default_tags: &["cryptography", "post-quantum"],
    },
    SourceDescriptor {
        id: "bitcoin-optech",
        name: "Bitcoin Optech",
        area: Area::Crypto,
        kind: SourceKind::RssAtom,
        url: "https://bitcoinops.org/feed.xml",
        authority_weight: 8.3,
        is_academic_paper: false,
        default_tags: &["consensus", "cryptography"],
    },
    SourceDescriptor {
        id: "marginal-revolution",
        name: "Marginal Revolution",
        area: Area::Econ,
        kind: SourceKind::RssAtom,
        url: "https://marginalrevolution.com/feed",
        authority_weight: 8.0,
        is_academic_paper: false,
        default_tags: &["macroeconomics", "market-design"],
    },
    SourceDescriptor {
        id: "the-diplomat",
        name: "The Diplomat",
        area: Area::Geopolitics,
        kind: SourceKind::RssAtom,
        url: "https://thediplomat.com/feed/",
        authority_weight: 8.2,
        is_academic_paper: false,
        default_tags: &["geopolitics", "defense-strategy"],
    },
    SourceDescriptor {
        id: "brookings",
        name: "Brookings Institution",
        area: Area::Geopolitics,
        kind: SourceKind::RssAtom,
        url: "https://www.brookings.edu/feed/",
        authority_weight: 8.5,
        is_academic_paper: false,
        default_tags: &["geopolitics", "tech-policy"],
    },
    SourceDescriptor {
        id: "nautilus",
        name: "Nautilus",
        area: Area::Philosophy,
        kind: SourceKind::RssAtom,
        url: "https://nautil.us/feed/",
        authority_weight: 8.1,
        is_academic_paper: false,
        default_tags: &["philosophy-of-science", "cognitive-science"],
    },
    SourceDescriptor {
        id: "psyche-essays",
        name: "Psyche (Aeon)",
        area: Area::Philosophy,
        kind: SourceKind::RssAtom,
        url: "https://psyche.co/feed",
        authority_weight: 8.0,
        is_academic_paper: false,
        default_tags: &["cognitive-science", "epistemology"],
    },
];

/// Looks up a configured source descriptor by its unique slug ID.
pub fn source_by_id(id: &str) -> Option<&'static SourceDescriptor> {
    SOURCES.iter().find(|s| s.id == id)
}

/// Returns an iterator over all configured sources belonging to a given area.
pub fn sources_by_area(area: Area) -> impl Iterator<Item = &'static SourceDescriptor> {
    SOURCES.iter().filter(move |s| s.area == area)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tags::CANON_TAGS;
    use std::collections::{HashMap, HashSet};
    use std::net::IpAddr;
    use url::Url;

    #[test]
    fn test_source_ids_are_unique_and_valid_slugs() {
        let mut seen = HashSet::new();
        for src in SOURCES {
            assert!(!src.id.is_empty(), "source id must not be empty");
            assert!(
                !src.id.starts_with('-') && !src.id.ends_with('-') && !src.id.contains("--"),
                "invalid slug hyphens in source id: {}",
                src.id
            );
            assert!(
                src.id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
                "source id must be lowercase ASCII kebab-case: {}",
                src.id
            );
            assert!(
                seen.insert(src.id),
                "duplicate source id detected: {}",
                src.id
            );
        }
    }

    #[test]
    fn test_source_urls_are_unique_valid_https_and_safe() {
        let mut seen_urls = HashSet::new();
        for src in SOURCES {
            assert!(
                !src.url.chars().any(|c| c.is_whitespace() || c.is_control()),
                "source {} URL contains whitespace or control chars: {:?}",
                src.id,
                src.url
            );
            let parsed = Url::parse(src.url)
                .unwrap_or_else(|e| panic!("source {} has invalid URL {}: {}", src.id, src.url, e));
            assert_eq!(
                parsed.scheme(),
                "https",
                "source {} must use https: {}",
                src.id,
                src.url
            );
            assert!(
                parsed.fragment().is_none(),
                "source {} URL must not include fragment: {}",
                src.id,
                src.url
            );
            let host = parsed
                .host_str()
                .unwrap_or_else(|| panic!("source {} missing host: {}", src.id, src.url))
                .to_ascii_lowercase();
            assert!(
                host.contains('.') && host != "localhost" && !host.ends_with(".local"),
                "source {} has unsafe/invalid host: {}",
                src.id,
                host
            );
            if let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>() {
                panic!("source {} must not point to raw IP literal: {}", src.id, ip);
            }

            let mut canonical = parsed.clone();
            let _ = canonical.set_host(Some(&host));
            let key = canonical.as_str().trim_end_matches('/').to_string();
            assert!(
                seen_urls.insert(key.clone()),
                "duplicate source URL detected for {}: {}",
                src.id,
                key
            );
        }
    }

    #[test]
    fn test_source_names_and_weights_are_valid() {
        for src in SOURCES {
            assert!(
                !src.name.trim().is_empty() && src.name == src.name.trim(),
                "source {} name must be non-empty and trimmed: {:?}",
                src.id,
                src.name
            );
            assert!(
                !src.name.chars().any(|c| c.is_control()),
                "source {} name contains control chars: {:?}",
                src.id,
                src.name
            );
            assert!(
                src.authority_weight.is_finite()
                    && src.authority_weight > 0.0
                    && src.authority_weight <= 10.0,
                "source {} authority_weight out of (0, 10]: {}",
                src.id,
                src.authority_weight
            );
        }
    }

    #[test]
    fn test_source_default_tags_are_canonical_and_unique() {
        let canon_slugs: HashSet<&str> = CANON_TAGS.iter().map(|t| t.slug).collect();
        for src in SOURCES {
            assert!(
                !src.default_tags.is_empty(),
                "source {} must declare at least one default tag",
                src.id
            );
            let mut per_source = HashSet::new();
            for tag in src.default_tags {
                assert!(
                    canon_slugs.contains(tag),
                    "source {} uses non-canonical default tag {:?}",
                    src.id,
                    tag
                );
                assert!(
                    per_source.insert(*tag),
                    "source {} duplicates default tag {:?}",
                    src.id,
                    tag
                );
            }
        }
    }

    #[test]
    fn test_source_kind_matches_endpoint_contracts() {
        for src in SOURCES {
            let parsed = Url::parse(src.url).expect("valid url");
            let host = parsed.host_str().expect("host").to_ascii_lowercase();
            match src.kind {
                SourceKind::ArxivApi => {
                    assert_eq!(
                        host, "export.arxiv.org",
                        "ArxivApi source {} must query export.arxiv.org",
                        src.id
                    );
                    assert!(
                        src.is_academic_paper,
                        "ArxivApi source {} should have is_academic_paper = true",
                        src.id
                    );
                }
                SourceKind::HackerNewsApi => {
                    assert_eq!(
                        host, "hn.algolia.com",
                        "HackerNewsApi source {} must query hn.algolia.com",
                        src.id
                    );
                }
                SourceKind::HuggingFacePapersApi => {
                    assert_eq!(
                        host, "huggingface.co",
                        "HuggingFacePapersApi source {} must query huggingface.co",
                        src.id
                    );
                }
                SourceKind::RssAtom => {
                    assert_ne!(
                        host, "hn.algolia.com",
                        "RssAtom source {} should not point to Algolia JSON API",
                        src.id
                    );
                }
            }
        }
    }

    #[test]
    fn test_all_ten_areas_covered_and_balanced() {
        let mut counts: HashMap<Area, usize> = HashMap::new();
        for src in SOURCES {
            *counts.entry(src.area).or_insert(0) += 1;
        }
        assert_eq!(counts.len(), Area::ALL.len());
        let mut total = 0usize;
        for area in Area::ALL {
            let c = *counts.get(&area).unwrap_or(&0);
            assert!(
                c >= 6,
                "area {:?} has only {} sources; minimum balance threshold is 6",
                area,
                c
            );
            total += c;
        }
        assert_eq!(total, SOURCES.len());
        assert_eq!(SOURCES.len(), 106);
    }

    #[test]
    fn test_removed_dead_urls_do_not_regress() {
        let dead_urls = [
            "https://queue.acm.org/rss/feeds/queuecontent.xml",
            "https://cacm.acm.org/feed/",
            "https://jepsen.io/atom.xml",
            "https://martin.kleppmann.com/feed.xml",
            "https://ollama.com/blog/feed.xml",
            "https://leanprover-community.github.io/feed.xml",
            "https://golem.ph.utexas.edu/category/atom10.xml",
            "https://www.ams.org/rss/mathnews.rss",
            "https://physics.aps.org/rss/recent.xml",
            "https://home.cern/api/news/news/feed.rss",
            "https://www.paradigm.xyz/feed.xml",
            "https://cepr.org/rss/voxeu",
            "https://www.piie.com/rss.xml",
            "https://tcmblog.org/tr/feed/",
            "https://www.tepav.org.tr/tr/rss/blog",
            "https://carnegieendowment.org/rss/solr",
            "https://www.lawfaremedia.org/rss.xml",
            "https://edam.org.tr/feed/",
            "https://philsci-archive.pitt.edu/cgi/latest_tool?output=Atom",
            "https://www.santafe.edu/news-center/news/rss",
            "https://api.quantamagazine.org/v1/izar/feed/?section=mathematics",
            "https://api.quantamagazine.org/v1/izar/feed/?section=physics",
            "https://api.quantamagazine.org/v1/izar/feed/?section=biology",
        ];
        let active_urls: HashSet<&str> = SOURCES.iter().map(|s| s.url).collect();
        for dead in dead_urls {
            assert!(
                !active_urls.contains(dead),
                "broken/dead URL must not remain in SOURCES: {}",
                dead
            );
        }
    }

    #[test]
    fn test_source_lookup_helpers() {
        let jepsen = source_by_id("jepsen-io").expect("jepsen-io must exist");
        assert_eq!(jepsen.url, "https://jepsen.io/blog.rss");
        assert_eq!(jepsen.area, Area::Cs);

        assert!(source_by_id("nonexistent-source").is_none());
        assert!(source_by_id("").is_none());

        let geo: Vec<_> = sources_by_area(Area::Geopolitics).collect();
        assert_eq!(geo.len(), 10);
        assert!(geo.iter().any(|s| s.id == "meduza-en"));
        assert!(geo.iter().any(|s| s.id == "uik-panorama"));
    }
}
