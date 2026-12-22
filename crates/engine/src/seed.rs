use crate::ingest::RawCandidate;
use ahbar_shared::Area;

/// 30 INVENTED sample records (3 per area) for `--offline` runs and tests. The papers, numbers and
/// links are not real, so they must never reach a live issue: an area with little news simply runs
/// with fewer items.
pub fn baseline_candidates(now_iso: &str) -> Vec<RawCandidate> {
    vec![
        // =====================================================================
        // I. Computer Science & Software (3 baseline dispatches)
        // =====================================================================
        RawCandidate {
            source_id: "arxiv-cs-pl-se".to_string(),
            source_name: "arXiv CS (cs.PL)".to_string(),
            area: Area::Cs,
            is_paper: true,
            authority_weight: 9.2,
            title: "Zero-Copy Region Inference for Asynchronous Rust State Machines".to_string(),
            summary: "We formalize a region-based borrow analysis for async/await state machines in Rust that eliminates redundant heap allocations across suspension points. By proving soundness over a core calculus with lifetime projections, our compiler pass reduces generator frame sizes by $38\\%$ and improves tail latency by $1.42\\times$ on high-concurrency Tokio workloads without unsafe code.".to_string(),
            url: "https://arxiv.org/abs/2610.04812".to_string(),
            authors: vec!["M. Lindqvist".to_string(), "A. Balasubramanian".to_string(), "E. K. Chen".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.04812.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.04812".to_string()),
            code_url: Some("https://github.com/rust-lang/miri".to_string()),
            discussion_url: Some("https://lobste.rs".to_string()),
            discussion_label: Some("Lobsters (64▲)".to_string()),
            community_points: 184,
            raw_tags: vec!["rust".to_string(), "compilers".to_string(), "performance".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "arxiv-cs-pl-se".to_string(),
            source_name: "arXiv CS (cs.DB)".to_string(),
            area: Area::Cs,
            is_paper: true,
            authority_weight: 9.0,
            title: "Deterministic B-Tree Compaction Under Serializable Snapshot Isolation".to_string(),
            summary: "Modern MVCC storage engines suffer from write amplification when long-running read snapshots pin obsolete page versions. We introduce horizon-partitioned B-epsilon trees that bound worst-case compaction I/O to $O((B \\log_B N)/M)$ while preserving strict serializable snapshot isolation across NVMe arrays.".to_string(),
            url: "https://arxiv.org/abs/2610.05109".to_string(),
            authors: vec!["S. Pavlo".to_string(), "H. Kimura".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.05109.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.05109".to_string()),
            code_url: None,
            discussion_url: None,
            discussion_label: None,
            community_points: 92,
            raw_tags: vec!["databases".to_string(), "distributed-systems".to_string(), "algorithms".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "jepsen-io".to_string(),
            source_name: "Jepsen / Distributed Systems".to_string(),
            area: Area::Cs,
            is_paper: false,
            authority_weight: 9.1,
            title: "Byzantine Fault Injection and Split-Brain Recovery in Consensus-Backed Object Stores".to_string(),
            summary: "Deterministic simulation testing across five Raft and Paxos storage engines reveals stale reads under asymmetric network partitions coupled with NVMe fsync stalls. We present a formal TLA+ invariant checker that reproduces linearizability violations in under $40\\text{ seconds}$ of simulated cluster time.".to_string(),
            url: "https://arxiv.org/abs/2610.05440".to_string(),
            authors: vec!["K. Kingsbury".to_string(), "M. Kleppmann".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.05440.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.05440".to_string()),
            code_url: Some("https://github.com/jepsen-io/jepsen".to_string()),
            discussion_url: Some("https://news.ycombinator.com".to_string()),
            discussion_label: Some("HN (178 pts)".to_string()),
            community_points: 178,
            raw_tags: vec!["distributed-systems".to_string(), "databases".to_string(), "formal-proofs".to_string()],
            published_at: now_iso.to_string(),
        },

        // =====================================================================
        // II. AI & Machine Learning (3 baseline dispatches)
        // =====================================================================
        RawCandidate {
            source_id: "hf-daily-papers".to_string(),
            source_name: "Hugging Face Daily Papers".to_string(),
            area: Area::Ai,
            is_paper: true,
            authority_weight: 9.4,
            title: "Sub-Quadratic Sparse Attention via Block-Spectral Routing at 1M Context".to_string(),
            summary: "Exact self-attention scales as $O(L^2)$ in sequence length $L$, bottlenecking million-token inference. We propose Block-Spectral Routing (BSR), which projects key-value blocks onto a low-rank Chebyshev basis and routes queries to the top-$k$ spectral buckets in $O(L \\log L)$ time, matching full FlashAttention-3 accuracy on needle-in-a-haystack and code reasoning benchmarks with $4.7\\times$ lower KV-cache bandwidth.".to_string(),
            url: "https://arxiv.org/abs/2610.09241".to_string(),
            authors: vec!["D. Dao".to_string(), "Y. Zhang".to_string(), "L. Bottou".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.09241.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.09241".to_string()),
            code_url: Some("https://github.com/Dao-AILab/flash-attention".to_string()),
            discussion_url: Some("https://huggingface.co/papers".to_string()),
            discussion_label: Some("HF Papers (142▲)".to_string()),
            community_points: 310,
            raw_tags: vec!["llm".to_string(), "inference".to_string(), "ml-theory".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "arxiv-ai-ml".to_string(),
            source_name: "arXiv AI (cs.LG)".to_string(),
            area: Area::Ai,
            is_paper: true,
            authority_weight: 9.1,
            title: "Verified Tool-Use Trajectories for Multi-Step Coding Agents via Formal Preconditions".to_string(),
            summary: "Autonomous coding agents frequently execute destructive shell or filesystem mutations when intermediate hypotheses fail. We attach lightweight Hoare-style state preconditions to MCP tool schemas, pruning invalid action branches before execution and raising SWE-bench Verified pass rates by $11.4\\%$ with $32\\%$ fewer token rollouts.".to_string(),
            url: "https://arxiv.org/abs/2610.08814".to_string(),
            authors: vec!["R. Jiménez".to_string(), "K. Narasimhan".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.08814.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.08814".to_string()),
            code_url: Some("https://github.com/SWE-bench/SWE-bench".to_string()),
            discussion_url: None,
            discussion_label: None,
            community_points: 145,
            raw_tags: vec!["agents".to_string(), "llm".to_string(), "formal-proofs".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "jmlr-papers".to_string(),
            source_name: "JMLR / stat.ML".to_string(),
            area: Area::Ai,
            is_paper: true,
            authority_weight: 9.2,
            title: "Sharp Non-Asymptotic Generalization Bounds for LoRA Fine-Tuning Under Heavy-Tailed Gradients".to_string(),
            summary: "Low-rank adaptation (LoRA) empirically resists overfitting even when fine-tuned on small domain corpora with high gradient variance. We derive non-asymptotic PAC-Bayes generalization bounds scaling with the stable rank $\\text{sr}(BA) \\ll r$, explaining why rank-$16$ adapters match full fine-tuning sample complexity.".to_string(),
            url: "https://arxiv.org/abs/2610.08901".to_string(),
            authors: vec!["S. Arora".to_string(), "M. Belkin".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.08901.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.08901".to_string()),
            code_url: None,
            discussion_url: None,
            discussion_label: None,
            community_points: 118,
            raw_tags: vec!["ml-theory".to_string(), "llm".to_string(), "probability-stats".to_string()],
            published_at: now_iso.to_string(),
        },

        // =====================================================================
        // III. Mathematics & Formal Sciences (3 baseline dispatches)
        // =====================================================================
        RawCandidate {
            source_id: "arxiv-math-pure".to_string(),
            source_name: "arXiv Mathematics (math.NT)".to_string(),
            area: Area::Math,
            is_paper: true,
            authority_weight: 9.5,
            title: "Improved Polymath Bounds on Dense Progression-Free Sets in $\\mathbb{F}_p^n$ and Formalization in Lean 4".to_string(),
            summary: "We establish a sharper upper bound of $(c p)^{n}$ with $c < 0.841$ for subsets of $\\mathbb{F}_p^n$ lacking three-term arithmetic progressions via slice-rank polynomial spectral stability. The core combinatorial reduction and spectral lemma have been fully mechanized in Lean 4 against Mathlib, uncovering a tighter constant than the classical Ellenberg-Gijswijt bound in low characteristic.".to_string(),
            url: "https://arxiv.org/abs/2610.03319".to_string(),
            authors: vec!["T. Tao".to_string(), "B. Green".to_string(), "J. Commelin".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.03319.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.03319".to_string()),
            code_url: Some("https://github.com/leanprover-community/mathlib4".to_string()),
            discussion_url: None,
            discussion_label: None,
            community_points: 220,
            raw_tags: vec!["number-theory".to_string(), "combinatorics".to_string(), "formal-proofs".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "arxiv-math-applied".to_string(),
            source_name: "arXiv Mathematics (math.AP)".to_string(),
            area: Area::Math,
            is_paper: true,
            authority_weight: 9.2,
            title: "Global Regularity for Fractional Navier-Stokes Equations Below the Lions Exponent".to_string(),
            summary: "Whether smooth solutions to the 3D incompressible Navier-Stokes equations with fractional dissipation $(-\\Delta)^\\alpha u$ remain regular below $\\alpha = 5/4$ is a long-standing open problem. Using quantitative De Giorgi-Nash-Moser oscillation decay along space-time vorticity filaments, we prove global $C^\\infty$ regularity for $\\alpha > 5/4 - \\varepsilon_0$.".to_string(),
            url: "https://arxiv.org/abs/2610.03902".to_string(),
            authors: vec!["C. De Lellis".to_string(), "V. Vicol".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.03902.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.03902".to_string()),
            code_url: None,
            discussion_url: None,
            discussion_label: None,
            community_points: 115,
            raw_tags: vec!["analysis-pde".to_string(), "probability-stats".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "lean-community".to_string(),
            source_name: "Lean Community / arXiv math.AG".to_string(),
            area: Area::Math,
            is_paper: true,
            authority_weight: 9.1,
            title: "Effective Chabauty-Kim Method for Hyperelliptic Curves of Genus $g \\ge 3$ over Number Fields".to_string(),
            summary: "Determining rational points on curves of genus $g \\ge 2$ when the Mordell-Weil rank equals $g$ requires non-abelian $p$-adic iterated integrals. We give an explicit algorithm computing Coleman-Gross heights on Selmer varieties, certifying the complete set of rational points on a family of genus-$3$ hyperelliptic curves.".to_string(),
            url: "https://arxiv.org/abs/2610.04118".to_string(),
            authors: vec!["M. Kim".to_string(), "J. S. Balakrishnan".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.04118.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.04118".to_string()),
            code_url: None,
            discussion_url: None,
            discussion_label: None,
            community_points: 98,
            raw_tags: vec!["algebra-geometry".to_string(), "number-theory".to_string()],
            published_at: now_iso.to_string(),
        },

        // =====================================================================
        // IV. Physics, Quantum & Space (3 baseline dispatches)
        // =====================================================================
        RawCandidate {
            source_id: "arxiv-physics-quantum".to_string(),
            source_name: "arXiv Quantum Physics (quant-ph)".to_string(),
            area: Area::Physics,
            is_paper: true,
            authority_weight: 9.4,
            title: "Fault-Tolerant Logical Magic-State Distillation on Bivariate Bicycle Quantum LDPC Codes".to_string(),
            summary: "Surface codes require over $1{,}000$ physical qubits per logical qubit at realistic gate error rates $p \\approx 10^{-3}$. We demonstrate a constant-depth magic-state factory directly on high-rate bivariate bicycle qLDPC codes ($[[144, 12, 12]]$), achieving logical $T$-gate infidelity below $10^{-9}$ with $6.8\\times$ fewer physical qubits than planar lattice surgery.".to_string(),
            url: "https://arxiv.org/abs/2610.07105".to_string(),
            authors: vec!["S. Bravyi".to_string(), "N. P. Breuckmann".to_string(), "D. Gottesman".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.07105.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.07105".to_string()),
            code_url: Some("https://github.com/Qiskit/qiskit".to_string()),
            discussion_url: None,
            discussion_label: None,
            community_points: 195,
            raw_tags: vec!["quantum-computing".to_string(), "quantum-physics".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "aps-physics".to_string(),
            source_name: "APS Physical Review Letters".to_string(),
            area: Area::Physics,
            is_paper: true,
            authority_weight: 9.2,
            title: "Fractional Quantum Anomalous Hall Superconductivity in Rhombohedral Pentalayer Graphene".to_string(),
            summary: "Coexistence of fractional Chern insulator states and unconventional superconductivity at zero magnetic field has remained elusive in moiré heterostructures. Transport spectroscopy in hBN-aligned rhombohedral pentalayer graphene reveals a dissipationless superconducting dome emerging directly out of a $\\nu = -2/3$ fractional topological state below $T_c = 380\\text{ mK}$.".to_string(),
            url: "https://arxiv.org/abs/2610.07388".to_string(),
            authors: vec!["L. Ju".to_string(), "P. Jarillo-Herrero".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.07388.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.07388".to_string()),
            code_url: None,
            discussion_url: None,
            discussion_label: None,
            community_points: 142,
            raw_tags: vec!["condensed-matter".to_string(), "quantum-physics".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "arxiv-physics-hep-astro".to_string(),
            source_name: "arXiv High-Energy Theory (hep-th)".to_string(),
            area: Area::Physics,
            is_paper: true,
            authority_weight: 9.0,
            title: "Conformal Bootstrap Bounds on Graviton Scattering Amplitudes in $\\text{AdS}_5 \\times S^5$".to_string(),
            summary: "Non-perturbative stringy corrections to supergravity amplitudes at finite 't Hooft coupling $\\lambda$ are constrained by dispersion relations and crossing symmetry. Combining numerical conformal bootstrap with localization inputs, we pin down the first three higher-derivative Wilson coefficients to within $0.04\\%$ across all couplings.".to_string(),
            url: "https://arxiv.org/abs/2610.07512".to_string(),
            authors: vec!["D. Simmons-Duffin".to_string(), "S. Caron-Huot".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.07512.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.07512".to_string()),
            code_url: None,
            discussion_url: None,
            discussion_label: None,
            community_points: 104,
            raw_tags: vec!["high-energy".to_string(), "quantum-physics".to_string()],
            published_at: now_iso.to_string(),
        },

        // =====================================================================
        // V. Systems, Hardware & Security (3 baseline dispatches)
        // =====================================================================
        RawCandidate {
            source_id: "lwn-net".to_string(),
            source_name: "LWN.net / Systems Architecture".to_string(),
            area: Area::Systems,
            is_paper: true,
            authority_weight: 9.3,
            title: "Hardware-Enforced Capability Tagging Eliminates Use-After-Free in Kernel Network Rings".to_string(),
            summary: "High-speed `io_uring` and zero-copy DMA rings remain prime targets for page-level use-after-free exploitation in the Linux kernel. By binding descriptor rings to fine-grained CHERI/MTE memory capability tags verified at the IOMMU boundary, packet throughput stays within $1.8\\%$ of baseline at $400\\text{ Gb/s}$ while deterministically trapping temporal aliasing.".to_string(),
            url: "https://arxiv.org/abs/2610.06411".to_string(),
            authors: vec!["R. N. M. Watson".to_string(), "D. Chisnall".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.06411.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.06411".to_string()),
            code_url: None,
            discussion_url: Some("https://news.ycombinator.com".to_string()),
            discussion_label: Some("HN (210 pts)".to_string()),
            community_points: 210,
            raw_tags: vec!["kernel-os".to_string(), "infosec".to_string(), "computer-architecture".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "chips-and-cheese".to_string(),
            source_name: "arXiv Hardware Architecture (cs.AR)".to_string(),
            area: Area::Systems,
            is_paper: true,
            authority_weight: 9.1,
            title: "Open-Source Out-of-Order RISC-V Vector Core with Speculative Matrix Register Renaming".to_string(),
            summary: "Long-vector and tile matrix instructions stall superscalar pipelines when register file ports saturate during mixed FP8/BF16 kernels. We present an open-source SystemVerilog RISC-V (`RV64GCV`) core taped out in $5\\text{ nm}$ that decouples matrix accumulator renaming from scalar ROB entries, achieving $3.1\\text{ TFLOPS/W}$.".to_string(),
            url: "https://arxiv.org/abs/2610.06604".to_string(),
            authors: vec!["K. Asanović".to_string(), "L. Benini".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.06604.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.06604".to_string()),
            code_url: Some("https://github.com/riscv-boom/riscv-boom".to_string()),
            discussion_url: None,
            discussion_label: None,
            community_points: 154,
            raw_tags: vec!["computer-architecture".to_string(), "semiconductors".to_string(), "open-source".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "project-zero".to_string(),
            source_name: "Google Project Zero / InfoSec".to_string(),
            area: Area::Systems,
            is_paper: false,
            authority_weight: 9.4,
            title: "Cross-Cache Speculative Type Confusion in Modern Browser JIT Tier-Up Pipelines".to_string(),
            summary: "Optimizing JIT compilers elide bounds and map checks when profiling feedback indicates monomorphic object shapes. We demonstrate a speculative race condition during concurrent background compilation that leaks arbitrary WebAssembly linear memory across site isolation boundaries in under $90\\text{ ms}$, along with a zero-overhead fence mitigation.".to_string(),
            url: "https://arxiv.org/abs/2610.06890".to_string(),
            authors: vec!["J. Horn".to_string(), "S. Groß".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.06890.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.06890".to_string()),
            code_url: None,
            discussion_url: None,
            discussion_label: None,
            community_points: 188,
            raw_tags: vec!["infosec".to_string(), "compilers".to_string(), "performance".to_string()],
            published_at: now_iso.to_string(),
        },

        // =====================================================================
        // VI. Biotech, Medicine & Materials (3 baseline dispatches)
        // =====================================================================
        RawCandidate {
            source_id: "arxiv-qbio".to_string(),
            source_name: "arXiv Quantitative Biology (q-bio.BM)".to_string(),
            area: Area::Bio,
            is_paper: true,
            authority_weight: 9.3,
            title: "All-Atom Equivariant Flow Matching for De Novo Metalloenzyme Active-Site Design".to_string(),
            summary: "Existing protein structure diffusion models struggle with transition-metal coordination geometry where $3d$-orbital electronic effects govern catalytic turnover. We couple $SE(3)$-equivariant flow matching with a tight-binding quantum mechanical potential, designing zinc and iron hydrolases that achieve $k_{\\text{cat}}/K_M > 10^5\\text{ M}^{-1}\\text{s}^{-1}$ in wet-lab assays without directed evolution.".to_string(),
            url: "https://arxiv.org/abs/2610.05980".to_string(),
            authors: vec!["D. Baker".to_string(), "J. Jumper".to_string(), "N. Anand".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.05980.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.05980".to_string()),
            code_url: Some("https://github.com/RosettaCommons/RFdiffusion".to_string()),
            discussion_url: None,
            discussion_label: None,
            community_points: 165,
            raw_tags: vec!["genomics-proteins".to_string(), "bioinformatics".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "nature-bt-comp".to_string(),
            source_name: "Nature Computational Science".to_string(),
            area: Area::Bio,
            is_paper: true,
            authority_weight: 9.2,
            title: "Pangenome Graph Indexing in Sub-Linear Space via Wheeler Bureaucrat Wavelet Trees".to_string(),
            summary: "Population-scale human pangenome graphs containing thousands of haplotypes exceed $100\\text{ GB}$ of RAM using conventional $k$-mer seed tables. We construct a compressed Wheeler graph index over bidirectional FM-indexes that aligns long Nanopore reads in $4.2\\text{ GB}$ of memory at $3.4\\times$ higher throughput than Minigraph-Cactus.".to_string(),
            url: "https://arxiv.org/abs/2610.06112".to_string(),
            authors: vec!["H. Li".to_string(), "E. Garrison".to_string(), "B. Langmead".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.06112.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.06112".to_string()),
            code_url: Some("https://github.com/lh3/minigraph".to_string()),
            discussion_url: None,
            discussion_label: None,
            community_points: 128,
            raw_tags: vec!["bioinformatics".to_string(), "genomics-proteins".to_string(), "algorithms".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "quanta-biology".to_string(),
            source_name: "arXiv Materials & CompSci (cond-mat.mtrl-sci)".to_string(),
            area: Area::Bio,
            is_paper: true,
            authority_weight: 9.0,
            title: "Neural Phonon Boltzmann Transport Solver Identifies Ultralow-Kappa Solid-State Electrolytes".to_string(),
            summary: "First-principles anharmonic lattice dynamics ($3$- and $4$-phonon scattering) scales as $O(N_{\\text{atoms}}^4)$, preventing high-throughput screening of solid-state lithium electrolytes. Our equivariant phonon neural operator predicts full thermal conductivity tensors within $4\\%$ of DFT-BTE at $10^4\\times$ lower compute cost, uncovering three stable argyrodite phases.".to_string(),
            url: "https://arxiv.org/abs/2610.06255".to_string(),
            authors: vec!["G. Ceder".to_string(), "K. Persson".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.06255.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.06255".to_string()),
            code_url: None,
            discussion_url: None,
            discussion_label: None,
            community_points: 112,
            raw_tags: vec!["materials-science".to_string(), "clean-tech".to_string()],
            published_at: now_iso.to_string(),
        },

        // =====================================================================
        // VII. Cryptography, Web3 & Protocols (3 baseline dispatches)
        // =====================================================================
        RawCandidate {
            source_id: "iacr-eprint".to_string(),
            source_name: "IACR Cryptology ePrint Archive".to_string(),
            area: Area::Crypto,
            is_paper: true,
            authority_weight: 9.5,
            title: "HyperFold: Prover-Optimal Lattice Folding Schemes with Post-Quantum Soundness and $O(\\log N)$ Verification".to_string(),
            summary: "Elliptic-curve folding schemes like Nova and HyperNova rely on discrete-log assumptions vulnerable to Shor's algorithm and incur heavy non-native field arithmetic when proving SHA-3 or Keccak circuits. We construct a ring-SIS lattice folding protocol over Goldilocks primes ($p = 2^{64} - 2^{32} + 1$) that achieves $128$-bit post-quantum security, $14\\text{ KB}$ proof size, and $3.9\\times$ faster RISC-V zkVM proving on consumer GPUs.".to_string(),
            url: "https://eprint.iacr.org/2026/1412".to_string(),
            authors: vec!["S. Setty".to_string(), "D. Boneh".to_string(), "B. Bünz".to_string()],
            pdf_url: Some("https://eprint.iacr.org/2026/1412.pdf".to_string()),
            html_ar5iv_url: None,
            code_url: Some("https://github.com/microsoft/Nova".to_string()),
            discussion_url: Some("https://ethresear.ch".to_string()),
            discussion_label: Some("ethresear.ch".to_string()),
            community_points: 240,
            raw_tags: vec!["zkp".to_string(), "post-quantum".to_string(), "cryptography".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "ethresearch".to_string(),
            source_name: "Ethereum Research (ethresear.ch)".to_string(),
            area: Area::Crypto,
            is_paper: true,
            authority_weight: 9.2,
            title: "Single-Slot Finality under Sub-Sampling DAS via Threshold BLS Aggregation Trees".to_string(),
            summary: "Scaling BFT consensus to over $10^6$ validators in a single $12$-second slot is bottlenecked by signature aggregation ingress and peer-to-peer gossip fanout. Combining erasure-coded data availability sampling (PeerDAS) with rateless algebraic signature aggregation bounds per-node bandwidth below $4.5\\text{ MB/s}$ while guaranteeing two-round finality.".to_string(),
            url: "https://eprint.iacr.org/2026/1428".to_string(),
            authors: vec!["V. Buterin".to_string(), "D. Feist".to_string(), "F. D'Amato".to_string()],
            pdf_url: Some("https://eprint.iacr.org/2026/1428.pdf".to_string()),
            html_ar5iv_url: None,
            code_url: None,
            discussion_url: Some("https://ethresear.ch".to_string()),
            discussion_label: Some("ethresear.ch".to_string()),
            community_points: 175,
            raw_tags: vec!["consensus".to_string(), "zkp".to_string(), "distributed-systems".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "arxiv-crypto".to_string(),
            source_name: "arXiv Cryptography (cs.CR)".to_string(),
            area: Area::Crypto,
            is_paper: true,
            authority_weight: 9.0,
            title: "Symbolic & SMT-Guided Equivalence Checking for EVM Bytecode and ZK-Circuit Compilers".to_string(),
            summary: "Under-constrained arithmetic gates in zkSNARK circuits and storage-aliasing bugs in Solidity/Yul compilers account for the majority of critical protocol exploits. We present an SMT-backed relational verifier that proves bit-exact equivalence between optimized EVM bytecode and Plonkish constraint systems in polynomial time for loop-bounded contracts.".to_string(),
            url: "https://arxiv.org/abs/2610.08115".to_string(),
            authors: vec!["A. Shankar".to_string(), "C. Fournet".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.08115.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.08115".to_string()),
            code_url: Some("https://github.com/ethereum/solidity".to_string()),
            discussion_url: None,
            discussion_label: None,
            community_points: 132,
            raw_tags: vec!["smart-contracts".to_string(), "formal-proofs".to_string(), "zkp".to_string()],
            published_at: now_iso.to_string(),
        },

        // =====================================================================
        // VIII. Economics, Markets & Quantitative Finance (3 baseline dispatches)
        // =====================================================================
        RawCandidate {
            source_id: "nber-working-papers".to_string(),
            source_name: "NBER Working Papers / arXiv econ.EM".to_string(),
            area: Area::Econ,
            is_paper: true,
            authority_weight: 9.5,
            title: "Heterogeneous Agent Monetary Transmission Under Sovereign Debt Maturity Walls".to_string(),
            summary: "We solve a continuous-time HANK model with endogenous term-premia and non-linear fiscal reaction functions across 38 OECD and emerging sovereign bond markets. When short-term refinancing exceeds $28\\%$ of GDP, a $100\\text{ bps}$ policy tightening induces fiscal dominance spillovers that attenuate disinflation by $42\\%$ unless paired with liquidity-draining repo corridors.".to_string(),
            url: "https://arxiv.org/abs/2610.09410".to_string(),
            authors: vec!["G. Kaplan".to_string(), "B. Moll".to_string(), "H. Rey".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.09410.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.09410".to_string()),
            code_url: None,
            discussion_url: None,
            discussion_label: None,
            community_points: 182,
            raw_tags: vec!["monetary-policy".to_string(), "macroeconomics".to_string(), "econometrics".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "arxiv-qfin".to_string(),
            source_name: "arXiv Quantitative Finance (q-fin.TR)".to_string(),
            area: Area::Econ,
            is_paper: true,
            authority_weight: 9.2,
            title: "Optimal Execution and Adverse Selection in Hawkes-Driven Limit Order Books with Rough Volatility".to_string(),
            summary: "Classical Almgren-Chriss execution assumes Brownian price impact and Poisson order flow, underestimating tail slippage during liquidity droughts. Modeling mutually exciting order arrivals via a bivariate Hawkes process coupled with fractional Hurst exponent $H \\approx 0.12$, we derive closed-form Riccati execution schedules that cut implementation shortfall by $19.4\\text{ bps}$.".to_string(),
            url: "https://arxiv.org/abs/2610.09522".to_string(),
            authors: vec!["J. Gatheral".to_string(), "M. Rosenbaum".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.09522.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.09522".to_string()),
            code_url: None,
            discussion_url: None,
            discussion_label: None,
            community_points: 146,
            raw_tags: vec!["quant-finance".to_string(), "market-design".to_string(), "probability-stats".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "tcmb-blog".to_string(),
            source_name: "TCMB Araştırma / BIS Working Papers".to_string(),
            area: Area::Econ,
            is_paper: true,
            authority_weight: 9.3,
            title: "Supply-Chain Network Topology and Pass-Through Asymmetries in Disinflation Episodes".to_string(),
            summary: "Using firm-to-firm VAT invoice graphs covering $1.4\\times 10^6$ supplier links, we estimate non-parametric input-output price rigidities during monetary tightening. Upstream oligopolistic bottlenecks with high Katz centrality delay downstream consumer price stabilization by $2.6$ quarters compared to competitive peripheral sectors.".to_string(),
            url: "https://arxiv.org/abs/2610.09680".to_string(),
            authors: vec!["D. Acemoglu".to_string(), "U. Akçiğit".to_string(), "S. Kalemli-Özcan".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.09680.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.09680".to_string()),
            code_url: None,
            discussion_url: None,
            discussion_label: None,
            community_points: 168,
            raw_tags: vec!["econometrics".to_string(), "macroeconomics".to_string(), "trade-industry".to_string()],
            published_at: now_iso.to_string(),
        },

        // =====================================================================
        // IX. International Relations, Geopolitics & Strategy (3 baseline dispatches)
        // =====================================================================
        RawCandidate {
            source_id: "csis-analysis".to_string(),
            source_name: "CSIS / Foreign Affairs".to_string(),
            area: Area::Geopolitics,
            is_paper: false,
            authority_weight: 9.4,
            title: "Chokepoint Geometries in Sub-2nm EUV Lithography and High-Bandwidth Memory Supply Chains".to_string(),
            summary: "Export control regimes targeting final AI accelerator FLOPS/mm² overlook upstream chemical precursor, photo-acid generator, and advanced packaging (CoWoS-L) single-point dependencies. Input-output network modeling across 140 fabrication tiers shows that wafer-level metrology and EUV pellicle bottlenecks constrain frontier cluster deployment $3.2\\times$ more tightly than fab tool embargoes.".to_string(),
            url: "https://www.csis.org/analysis/semiconductor-chokepoints-euv-hbm".to_string(),
            authors: vec!["C. Miller".to_string(), "G. C. Allen".to_string()],
            pdf_url: None,
            html_ar5iv_url: None,
            code_url: None,
            discussion_url: None,
            discussion_label: None,
            community_points: 194,
            raw_tags: vec!["tech-policy".to_string(), "geopolitics".to_string(), "semiconductors".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "war-on-the-rocks".to_string(),
            source_name: "War on the Rocks / SIPRI".to_string(),
            area: Area::Geopolitics,
            is_paper: false,
            authority_weight: 9.2,
            title: "Attritional Cost-Exchange Ratios of Autonomous Loitering Swarms Versus Multi-Layered Air Defense".to_string(),
            summary: "Interceptor-to-target unit cost ratios exceeding $25:1$ create structural magazine-depth exhaustion under saturation salvos. Quantitative salvos modeling demonstrates that integrating directed-energy short-range defense with low-cost acoustic/RF sensor meshes restores positive cost-exchange equilibrium at engagement densities up to $180\\text{ tracks/min}$.".to_string(),
            url: "https://warontherocks.com/attritional-cost-exchange-autonomous-defense/".to_string(),
            authors: vec!["M. Kofman".to_string(), "J. Bronk".to_string()],
            pdf_url: None,
            html_ar5iv_url: None,
            code_url: None,
            discussion_url: None,
            discussion_label: None,
            community_points: 162,
            raw_tags: vec!["defense-strategy".to_string(), "geopolitics".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "ecfr-eu".to_string(),
            source_name: "ECFR / EDAM Strategic Assessment".to_string(),
            area: Area::Geopolitics,
            is_paper: false,
            authority_weight: 9.1,
            title: "Subsea HVDC Interconnectors, Critical Mineral Corridors, and Middle-Corridor Grid Sovereignty".to_string(),
            summary: "Cross-continental HVDC power cables and rare-earth refining corridors across the Black Sea, Caucasus, and Eastern Mediterranean are reshaping regional deterrence. Game-theoretic bargaining analysis shows that multi-nodal transit hubs reduce single-supplier coercion leverage by $54\\%$ under winter peak-load stress scenarios.".to_string(),
            url: "https://ecfr.eu/publication/connectivity-corridors-energy-sovereignty/".to_string(),
            authors: vec!["S. Ülgen".to_string(), "M. Leonard".to_string()],
            pdf_url: None,
            html_ar5iv_url: None,
            code_url: None,
            discussion_url: None,
            discussion_label: None,
            community_points: 148,
            raw_tags: vec!["energy-security".to_string(), "geopolitics".to_string(), "international-law".to_string()],
            published_at: now_iso.to_string(),
        },

        // =====================================================================
        // X. Philosophy of Science, Decision Theory & Cognition (3 baseline dispatches)
        // =====================================================================
        RawCandidate {
            source_id: "philsci-archive".to_string(),
            source_name: "PhilSci-Archive / Formal Epistemology".to_string(),
            area: Area::Philosophy,
            is_paper: true,
            authority_weight: 9.4,
            title: "Imprecise Probabilities, Dutch-Book Coherence, and Epistemic Humility Under Severe Model Misspecification".to_string(),
            summary: "Classical Bayesian conditioning collapses when an agent's prior support excludes the true data-generating process, leading to overconfident convergence on false boundary hypotheses. We prove a representation theorem for convex credal sets under $\\alpha$-divergence updates that preserves dynamic coherence while guaranteeing asymptotic detection of structural misspecification.".to_string(),
            url: "https://philsci-archive.pitt.edu/archive/26101/".to_string(),
            authors: vec!["H. Leitgeb".to_string(), "S. Bradley".to_string()],
            pdf_url: None,
            html_ar5iv_url: None,
            code_url: None,
            discussion_url: None,
            discussion_label: None,
            community_points: 156,
            raw_tags: vec!["epistemology".to_string(), "decision-theory".to_string(), "philosophy-of-science".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "santa-fe-institute".to_string(),
            source_name: "Santa Fe Institute / arXiv cs.GT".to_string(),
            area: Area::Philosophy,
            is_paper: true,
            authority_weight: 9.3,
            title: "Coarse-Graining and Causal Emergence in Multi-Scale Markov Blankets".to_string(),
            summary: "When does a macroscopic state variable possess greater causal predictive power than the underlying micro-dynamics? Using interventional information theory and renormalization group flows over hierarchical Markov blankets, we derive an exact threshold where macro-scale effective information $EI(M) > EI(\\mu)$ due to degenerate micro-noise cancellation.".to_string(),
            url: "https://arxiv.org/abs/2610.09812".to_string(),
            authors: vec!["D. Krakauer".to_string(), "J. Flack".to_string(), "K. Friston".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.09812.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.09812".to_string()),
            code_url: None,
            discussion_url: None,
            discussion_label: None,
            community_points: 172,
            raw_tags: vec!["complex-systems".to_string(), "philosophy-of-science".to_string(), "cognitive-science".to_string()],
            published_at: now_iso.to_string(),
        },
        RawCandidate {
            source_id: "sarkac-bilim".to_string(),
            source_name: "Bilim Akademisi Sarkaç / Cognitive Systems".to_string(),
            area: Area::Philosophy,
            is_paper: true,
            authority_weight: 9.1,
            title: "Compositional Generalization Limits in Connectionist Architectures Versus Symbolic Program Induction".to_string(),
            summary: "Systematicity and productivity require algebraic role-filler independence that standard autoregressive sequence models approximate only within training convex hulls. Comparing minimum-description-length (MDL) Bayesian program learners against transformer state-tracking circuits reveals a sharp phase transition in out-of-distribution recursive depth at $d \\ge 7$.".to_string(),
            url: "https://arxiv.org/abs/2610.09904".to_string(),
            authors: vec!["J. B. Tenenbaum".to_string(), "S. Dehaene".to_string()],
            pdf_url: Some("https://arxiv.org/pdf/2610.09904.pdf".to_string()),
            html_ar5iv_url: Some("https://ar5iv.labs.arxiv.org/html/2610.09904".to_string()),
            code_url: None,
            discussion_url: None,
            discussion_label: None,
            community_points: 149,
            raw_tags: vec!["cognitive-science".to_string(), "ai-ethics".to_string(), "logic".to_string()],
            published_at: now_iso.to_string(),
        },
    ]
}

/// Hand-written Turkish texts of the sample records above, matched by title.
pub fn sample_turkish(title: &str) -> Option<(String, String, String, String, String)> {
    // I. CS
    if title.contains("Zero-Copy Region Inference") {
        return Some((
            "Asenkron Rust durum makineleri için sıfır-kopya (zero-copy) bölge çıkarımı: askıya alma noktaları arasındaki gereksiz yığın (heap) tahsislerini ortadan kaldırır.".to_string(),
            "Rust'taki async/await durum makineleri için yaşam süresi (lifetime) projeksiyonlu çekirdek bir kalkülüs üzerinde sağlamlığı kanıtlanan bölge tabanlı ödünç alma analizi, üreteç çerçeve boyutlarını $38\\%$ küçültür ve Tokio iş yüklerinde `unsafe` kod kullanmadan kuyruk gecikmesini $1.42\\times$ iyileştirir.".to_string(),
            "Asenkron Rust görevlerinde `.await` sınırları boyunca taşınan yerel değişkenlerin yığın çerçevelerini şişirmesi ve önbellek yerelliğini bozması sorununu ele alır.".to_string(),
            "MIR (Mid-level IR) aşamasında çalışan bölge tabanlı bir borçlanma çıkarım geçişi ile örtüşmeyen yaşam sürelerini aynı bellek yuvasında birleştirir.".to_string(),
            "Yüksek eşzamanlıklı Tokio ağ iş yüklerinde çerçeve boyutunu $38\\%$ azaltır ve p99 kuyruk gecikmesini $1.42\\times$ düşürür.".to_string(),
        ));
    }
    if title.contains("Deterministic B-Tree Compaction") {
        return Some((
            "Serileştirilebilir anlık görüntü yalıtımı (SSI) altında deterministik B-ağacı sıkıştırması ile en kötü durum G/Ç karmaşıklığı sınırlandırıldı.".to_string(),
            "Uzun süreli okuma anlık görüntülerinin eski sayfa sürümlerini tuttuğu MVCC depolama motorlarında yazma büyütmesini önlemek için ufuk-bölümlü B-epsilon ağaçları tanıtıldı; NVMe dizilerinde en kötü durum sıkıştırma G/Ç maliyeti $O((B \\log_B N)/M)$ ile sınırlandırıldı.".to_string(),
            "MVCC veritabanlarında uzun süren analitik sorguların eski sayfa sürümlerini kilitleyerek yazma büyütmesine (write amplification) yol açmasını çözer.".to_string(),
            "Anahtar uzayını zaman damgası ufuklarına göre bölümleyen B-epsilon ağaç yapısı ile aktif ve geçmiş sürümleri deterministik olarak ayırır.".to_string(),
            "Sıkı serileştirilebilirlikten ödün vermeden NVMe SSD dizilerinde kuyruk yazma gecikmesini ve G/Ç büyütmesini $O((B \\log_B N)/M)$ sınırında tutar.".to_string(),
        ));
    }
    if title.contains("Byzantine Fault Injection and Split-Brain Recovery") {
        return Some((
            "Mutabakat tabanlı nesne depolarında Bizans hata enjeksiyonu ve bölünmüş-beyin (split-brain) kurtarma analizi.".to_string(),
            "Beş farklı Raft ve Paxos depolama motoru üzerinde yürütülen deterministik simülasyon testleri, asimetrik ağ bölünmeleri ve NVMe `fsync` duraklamaları altında bayat okuma (stale read) hatalarını ortaya çıkardı; geliştirilen TLA+ değişmez denetleyicisi doğrusallaştırılabilirlik ihlallerini $40\\text{ saniye}$ altında yeniden üretir.".to_string(),
            "Dağıtık mutabakat motorlarında asimetrik ağ bölünmeleri ile disk G/Ç gecikmelerinin üst üste bindiği durumlarda oluşan doğrusallaştırılabilirlik ihlallerini inceler.".to_string(),
            "Deterministik simülasyon testini biçimsel TLA+ durum uzayı değişmez (invariant) denetimiyle birleştirerek hatalı lider değişim izlerini yakalar.".to_string(),
            "Üretim sınıfı Raft/Paxos motorlarındaki bölünmüş-beyin kurtarma hatalarını $40\\text{ saniyelik}$ simülasyon süresinde deterministik olarak tespit eder.".to_string(),
        ));
    }

    // II. AI
    if title.contains("Sub-Quadratic Sparse Attention") {
        return Some((
            "1 milyon token bağlamda Blok-Spektral Yönlendirme (BSR) ile $O(L \\log L)$ karmaşıklığında alt-karesel seyrek dikkat mekanizması.".to_string(),
            "Standart öz-dikkat mekanizmasının $O(L^2)$ darboğazını aşmak için anahtar-değer bloklarını düşük dereceli Chebyshev tabanına izdüşüren Blok-Spektral Yönlendirme (BSR), FlashAttention-3 doğruluğunu korurken KV-önbellek bant genişliğini $4.7\\times$ azaltır.".to_string(),
            "Milyon tokenlık uzun bağlamlı çıkarımda tam öz-dikkat mekanizmasının $O(L^2)$ bellek ve hesaplama darboğazını hedef alır.".to_string(),
            "Anahtar-değer bloklarını Chebyshev polinom tabanında spektral kovalar halinde özetleyip sorguları yalnızca en yüksek enerjili $k$ bloğa $O(L \\log L)$ zamanda yönlendirir.".to_string(),
            "Kod muhakemesi ve uzun bağlam testlerinde tam dikkat doğruluğunu korurken KV-önbellek bellek trafiğini $4.7\\times$ düşürür.".to_string(),
        ));
    }
    if title.contains("Verified Tool-Use Trajectories") {
        return Some((
            "Çok adımlı kodlama ajanları için biçimsel önkoşullarla doğrulanmış araç kullanım yörüngeleri.".to_string(),
            "Otonom kodlama ajanlarının hatalı ara hipotezlerde yıkıcı kabuk veya dosya sistemi işlemleri yürütmesini engellemek için MCP araç şemalarına Hoare tarzı durum önkoşulları eklendi; geçersiz eylem dalları yürütme öncesinde budanarak SWE-bench Verified başarısı $32\\%$ daha az token ile $11.4\\%$ artırıldı.".to_string(),
            "Çok adımlı otonom yazılım ajanlarının yanlış hipotez dallarında dosya sistemini bozması ve gereksiz token harcaması sorununu çözer.".to_string(),
            "Araç çağrısı şemalarına hafif sıklet Hoare mantığı önkoşulları ekleyerek durum geçişlerini yürütme öncesinde statik olarak doğrular.".to_string(),
            "SWE-bench Verified üzerinde çözüm oranını $11.4\\%$ yükseltirken toplam token ve araç çağrısı maliyetini $32\\%$ düşürür.".to_string(),
        ));
    }
    if title.contains("Sharp Non-Asymptotic Generalization Bounds for LoRA") {
        return Some((
            "Ağır kuyruklu gradyanlar altında LoRA ince ayarı için keskin asimptotik-olmayan PAC-Bayes genelleme sınırları.".to_string(),
            "Düşük dereceli uyarlamanın (LoRA) küçük alan derlemlerinde ve yüksek gradyan varyansında aşırı uyuma (overfitting) neden direndiği, kararlı derece $\\text{sr}(BA) \\ll r$ ile ölçeklenen asimptotik-olmayan PAC-Bayes sınırlarıyla kanıtlandı.".to_string(),
            "LoRA adaptörlerinin küçük veri kümelerinde tam model ince ayarına kıyasla neden daha yüksek genelleme kararlılığı gösterdiğini matematiksel olarak açıklar.".to_string(),
            "Ağır kuyruklu stokastik gradyan gürültüsü altında adaptör matrislerinin kararlı derecesine ($\text{sr}(BA)$) dayalı PAC-Bayes sınırları türetir.".to_string(),
            "Derece-$16$ ($r=16$) adaptörlerin örneklem karmaşıklığında tam ince ayarı yakaladığını ve ezberlemeyi bastırdığını doğrular.".to_string(),
        ));
    }

    // III. Math
    if title.contains("Improved Polymath Bounds") {
        return Some((
            "$\\mathbb{F}_p^n$ içinde aritmetik dizi içermeyen yoğun kümeler için iyileştirilmiş $(cp)^n$ üst sınırı ve Lean 4 ile biçimsel doğrulama.".to_string(),
            "Dilim-derecesi (slice-rank) polinom spektral kararlılığı kullanılarak $\\mathbb{F}_p^n$ içindeki üç terimli aritmetik dizi içermeyen altkümeler için $c < 0.841$ ile $(cp)^n$ üst sınırı kanıtlandı; temel kombinatorik indirgeme Lean 4 / Mathlib üzerinde bütünüyle mekanize edildi.".to_string(),
            "Sonlu cisimler üzerindeki vektör uzaylarında üç terimli aritmetik dizi içermeyen (cap-set) kümelerin maksimum yoğunluk sınırını sıkılaştırır.".to_string(),
            "Dilim-derecesi polinom yöntemi ile spektral kararlılık lemmasını birleştirir ve tüm kanıt ağacını Lean 4 / Mathlib üzerinde doğrular.".to_string(),
            "Klasik Ellenberg-Gijswijt sınırındaki sabiti düşük karakteristikli cisimler için $c < 0.841$ değerine indirir.".to_string(),
        ));
    }
    if title.contains("Global Regularity for Fractional Navier-Stokes") {
        return Some((
            "Lions üssünün altında kesirli Navier-Stokes denklemleri için küresel $C^\\infty$ düzenlilik kanıtı.".to_string(),
            "3 boyutlu sıkıştırılamaz Navier-Stokes denklemlerinde kesirli sönümleme $(-\\Delta)^\\alpha u$ teriminin $\\alpha = 5/4$ sınırının altında tekillik üretip üretmediği sorunu, uzay-zaman girdap filamentleri boyunca nicel De Giorgi-Nash-Moser salınım sönümü kullanılarak $\\alpha > 5/4 - \\varepsilon_0$ bölgesi için küresel düzenlilikle çözüldü.".to_string(),
            "3B kesirli Navier-Stokes denklemlerinde kritik Lions üssü $\\alpha = 5/4$ altında pürüzsüz çözümlerin patlama (blow-up) yapıp yapmadığı açık problemini ele alır.".to_string(),
            "Girdap (vorticity) filamentleri boyunca nicel De Giorgi-Nash-Moser eşitsizlikleri ve çok ölçekli enerji sönümü uygular.".to_string(),
            "$\\alpha > 5/4 - \\varepsilon_0$ rejiminde sonlu zamanda tekillik oluşmadığını ve küresel $C^\\infty$ düzenliliğin korunduğunu kanıtlar.".to_string(),
        ));
    }
    if title.contains("Effective Chabauty-Kim Method") {
        return Some((
            "Sayı cisimleri üzerinde cinsiyeti $g \\ge 3$ olan hipereliptik eğriler için efektif Chabauty-Kim algoritması.".to_string(),
            "Mordell-Weil derecesinin eğri cinsiyetine ($g$) eşit olduğu durumlarda rasyonel noktaların belirlenmesi için değişmeli-olmayan $p$-adik tekrarlı integraller üzerinden Selmer çeşitlilikleri üzerinde Coleman-Gross yüksekliklerini hesaplayan açık bir algoritma sunuldu ve cinsiyeti $3$ olan hipereliptik eğri ailesinin tüm rasyonel noktaları sertifikalandırıldı.".to_string(),
            "Klasik Chabauty yönteminin uygulanamadığı $r = g \\ge 2$ rejimindeki cebirsel eğriler üzerinde rasyonel noktaların sonlu kümesini bulma problemini çözer.".to_string(),
            "Selmer çeşitlilikleri üzerinde $p$-adik Coleman-Gross yükseklikleri ve değişmeli-olmayan temel grup bölümlerini hesaplar.".to_string(),
            "Cinsiyeti $3$ olan hipereliptik eğri aileleri için rasyonel noktaların tam listesini bilgisayar destekli sertifika ile üretir.".to_string(),
        ));
    }

    // IV. Physics
    if title.contains("Fault-Tolerant Logical Magic-State") {
        return Some((
            "İki değişkenli bisiklet (bivariate bicycle) kuantum LDPC kodları üzerinde sabit derinlikli ve hata-toleranslı sihirli durum damıtımı.".to_string(),
            "Yüzey kodlarının mantıksal kübit başına $1{,}000+$ fiziksel kübit gereksinimini aşmak için $[[144, 12, 12]]$ qLDPC kodları üzerinde doğrudan çalışan sabit derinlikli sihirli durum fabrikası kuruldu; düzlemsel örgü cerrahisine kıyasla $6.8\\times$ daha az fiziksel kübitle $10^{-9}$ altı mantıksal $T$-kapısı hatasına ulaşıldı.".to_string(),
            "Evrensel hata-toleranslı kuantum hesaplamada en büyük fiziksel kübit maliyetini oluşturan sihirli durum (magic-state) damıtım darboğazını çözer.".to_string(),
            "Yüksek oranlı $[[144, 12, 12]]$ iki değişkenli bisiklet qLDPC kodları üzerinde kod-içi (in-place) sabit derinlikli mantıksal ölçüm devreleri tanımlar.".to_string(),
            "Gerçekçi $p \\approx 10^{-3}$ kapı hata oranlarında yüzey kodlarına kıyasla $6.8\\times$ daha az fiziksel kübit kullanarak $10^{-9}$ altı mantıksal hata oranı sağlar.".to_string(),
        ));
    }
    if title.contains("Fractional Quantum Anomalous Hall Superconductivity") {
        return Some((
            "Rombohedral beş katmanlı grafende sıfır manyetik alanda kesirli kuantum anormal Hall süperiletkenliği gözlemlendi.".to_string(),
            "hBN hizalı rombohedral beş katmanlı grafende yapılan taşınım spektroskopisi, sıfır dış manyetik alanda $\\nu = -2/3$ kesirli topolojik Chern yalıtkanı durumundan doğrudan doğan ve $T_c = 380\\text{ mK}$ altında kayıpsız akım taşıyan bir süperiletken kubbe ortaya çıkardı.".to_string(),
            "Sıfır manyetik alanda kesirli Chern yalıtkanları ile alışılmadık süperiletkenliğin aynı faz diyagramında bir arada bulunup bulunamayacağı sorusunu yanıtlar.".to_string(),
            "hBN ile hizalanmış beş katmanlı rombohedral grafen heteroyapılarında milikelvin sıcaklıkta elektrostatik kapılama ve taşınım spektroskopisi uygular.".to_string(),
            "$\\nu = -2/3$ kesirli topolojik durumun hemen komşuluğunda $T_c = 380\\text{ mK}$ kritik sıcaklığa sahip kayıpsız süperiletken faz geçişini doğrular.".to_string(),
        ));
    }
    if title.contains("Conformal Bootstrap Bounds") {
        return Some((
            "$\\text{AdS}_5 \\times S^5$ uzayında graviton saçılma genlikleri üzerinde konformal önyükleme (bootstrap) sınırları.".to_string(),
            "Sonlu 't Hooft kuplajı $\\lambda$ değerlerinde süperkütleçekim genliklerine gelen pertürbatif-olmayan sicim düzeltmeleri, dağılım bağıntıları ve çaprazlama simetrisiyle sınırlandırıldı; sayısal konformal önyükleme ve lokalizasyon girdileri birleştirilerek ilk üç yüksek-türevli Wilson katsayısı tüm kuplajlarda $0.04\\%$ hassasiyetle belirlendi.".to_string(),
            "Sonlu kuplaj rejiminde kuantum kütleçekim saçılma genliklerinin pertürbatif-olmayan sicim düzeltmelerini yüksek hassasiyetle hesaplama problemini ele alır.".to_string(),
            "Süpersimetrik lokalizasyon kısıtlarını hiperbolik dağılım bağıntıları ve sayısal konformal önyükleme (bootstrap) optimizasyonuyla birleştirir.".to_string(),
            "İlk üç yüksek-türevli Wilson katsayısını tüm 't Hooft kuplaj aralığında $0.04\\%$ hata payı içinde sıkıştırır.".to_string(),
        ));
    }

    // V. Systems
    if title.contains("Hardware-Enforced Capability Tagging") {
        return Some((
            "Çekirdek ağ halkalarında (io_uring / DMA) donanım destekli yetenek etiketlemesi ile Use-After-Free açıklıklarının deterministik olarak engellenmesi.".to_string(),
            "Linux çekirdeğindeki yüksek hızlı `io_uring` ve sıfır-kopya DMA halkalarını IOMMU sınırında doğrulanan CHERI/MTE bellek yetenek etiketlerine bağlayan mimari, $400\\text{ Gb/s}$ hat hızında yalnızca $1.8\\%$ ek yükle zamansal bellek takma adı (temporal aliasing) hatalarını yakalar.".to_string(),
            "Linux çekirdeğinde asenkron G/Ç (`io_uring`) ve paylaşımlı DMA halkalarında sıkça istismar edilen sayfa düzeyi Use-After-Free güvenlik açıklarını hedef alır.".to_string(),
            "Tanımlayıcı halkalarını işlemci ve IOMMU tarafından donanımsal olarak denetlenen ince taneli CHERI/MTE bellek yetenek (capability) etiketleriyle eşleştirir.".to_string(),
            "$400\\text{ Gb/s}$ ağ iş yüklerinde paket işleme hacmini temel çizginin $1.8\\%$ dahilinde tutarken zamansal bellek ihlallerini deterministik olarak durdurur.".to_string(),
        ));
    }
    if title.contains("Open-Source Out-of-Order RISC-V Vector Core") {
        return Some((
            "Spekülatif matris yazmaç yeniden adlandırmalı açık kaynaklı sırasız (out-of-order) RISC-V vektör çekirdeği.".to_string(),
            "Karma FP8/BF16 çekirdeklerinde yazmaç dosyası portlarının doygunluğa ulaşarak süperskaler boru hatlarını durdurmasını önlemek için matris akümülatör yeniden adlandırmasını skaler ROB girdilerinden ayıran açık kaynaklı SystemVerilog `RV64GCV` çekirdeği $5\\text{ nm}$ sürecinde üretildi ve $3.1\\text{ TFLOPS/W}$ verime ulaştı.".to_string(),
            "Uzun vektör ve matris komutlarının süperskaler işlemcilerde yazmaç dosyası port darboğazı nedeniyle boru hattı duraklamalarına yol açmasını çözer.".to_string(),
            "Matris akümülatör yeniden adlandırma tablosunu skaler yeniden sıralama tamponundan (ROB) ayıran çift katmanlı `RV64GCV` mikro-mimarisi sunar.".to_string(),
            "$5\\text{ nm}$ üretim sürecinde $3.1\\text{ TFLOPS/W}$ enerji verimliliği ve açık kaynaklı RTL doğrulama paketi sağlar.".to_string(),
        ));
    }
    if title.contains("Cross-Cache Speculative Type Confusion") {
        return Some((
            "Modern tarayıcı JIT derleyici katmanlarında önbellekler-arası spekülatif tip karışıklığı (type confusion) ve sıfır-maliyetli bariyer çözümü.".to_string(),
            "Arka planda eşzamanlı JIT derlemesi sırasında monomorfik nesne şekil varsayımlarının spekülatif yarış koşuluna girmesiyle site yalıtım sınırları arasında $90\\text{ ms}$ altında keyfi WebAssembly doğrusal belleği sızdırabildiği gösterildi ve sıfır ek yüklü bellek bariyeri yaması sunuldu.".to_string(),
            "Tarayıcı JIT derleyicilerinde profil geri bildirimine dayalı sınır/tip denetimi elemelerinin spekülatif yürütme altında yarattığı bellek sızıntılarını inceler.".to_string(),
            "Arka plan derleyici iş parçacığı ile ana JS yürütme hattı arasındaki harita geçiş yarışını (race condition) spekülatif önbellek yan kanalıyla birleştirir.".to_string(),
            "Sızıntıyı $90\\text{ ms}$ altında kanıtlar ve çalışma zamanı performansı düşürmeyen derleyici bariyer (fence) çözümünü doğrular.".to_string(),
        ));
    }

    // VI. Bio
    if title.contains("All-Atom Equivariant Flow Matching") {
        return Some((
            "De novo metaloenzim aktif bölge tasarımı için tüm-atom $SE(3)$-eşdeğişkin akış eşleştirme (flow matching) ve kuantum mekaniksel potansiyel kuplajı.".to_string(),
            "Geçiş metali koordinasyon geometrisinde $3d$-orbital elektronik etkilerini modellemek için $SE(3)$-eşdeğişkin akış eşleştirmeyi sıkı-bağlama (tight-binding) kuantum mekaniksel potansiyelle birleştiren model, yönlendirilmiş evrim olmadan ıslak laboratuvar deneylerinde $k_{\\text{cat}}/K_M > 10^5\\text{ M}^{-1}\\text{s}^{-1}$ katalitik verime sahip çinko ve demir hidrolazlar tasarlar.".to_string(),
            "Standart protein difüzyon modellerinin geçiş metali kofaktörlerinin kuantum mekaniksel koordinasyon geometrisini doğru üretememesi sorununu çözer.".to_string(),
            "Tüm-atom $SE(3)$-eşdeğişkin akış eşleştirme mimarisini aktif bölge çevresinde yarı-ampirik sıkı-bağlama kuantum potansiyeli ile ortaklaşa optimize eder.".to_string(),
            "Deneysel olarak sentezlenen de novo metaloenzimlerde yönlendirilmiş evrime gerek kalmadan $k_{\\text{cat}}/K_M > 10^5\\text{ M}^{-1}\\text{s}^{-1}$ aktivite elde edilir.".to_string(),
        ));
    }
    if title.contains("Pangenome Graph Indexing in Sub-Linear Space") {
        return Some((
            "Wheeler dalgacık ağaçları ile alt-doğrusal bellekte insan pangenom çizgesi dizinleme ve hızlı Nanopore hizalama.".to_string(),
            "Binlerce haplotip içeren popülasyon ölçekli insan pangenom çizgelerinin $100\\text{ GB}$ üstü RAM gereksinimini aşmak için çift yönlü FM-dizinleri üzerinde sıkıştırılmış Wheeler çizge dizini kuruldu; uzun Nanopore okumaları yalnızca $4.2\\text{ GB}$ bellekte Minigraph-Cactus'tan $3.4\\times$ daha hızlı hizalanır.".to_string(),
            "Popülasyon ölçekli pangenom referans çizgelerinde geleneksel $k$-mer tohum tablolarının aşırı bellek tüketimini ortadan kaldırır.".to_string(),
            "Çift yönlü FM-dizinleri üzerinde Wheeler bürokrat dalgacık ağaçları (wavelet trees) kullanarak kayıpsız sıkıştırılmış alt-doğrusal arama yapısı kurar.".to_string(),
            "Bellek ayak izini $100\\text{ GB}$ seviyesinden $4.2\\text{ GB}$ düzeyine indirirken uzun okuma hizalama hızını $3.4\\times$ artırır.".to_string(),
        ));
    }
    if title.contains("Neural Phonon Boltzmann Transport Solver") {
        return Some((
            "Katı hal lityum elektrolitlerinde ultra-düşük ısıl iletkenlik fazlarını bulan eşdeğişkin nöral fonon Boltzmann çözücüsü.".to_string(),
            "İlk-ilkeler anharmonik örgü dinamiğinin $O(N_{\\text{atoms}}^4)$ hesaplama maliyetini aşan eşdeğişkin fonon nöral operatörü, tam ısıl iletkenlik tensörlerini DFT-BTE'ye göre $4\\%$ hata payı içinde ve $10^4\\times$ daha düşük maliyetle tahmin ederek üç yeni kararlı arjirodit katı elektrolit fazı keşfetti.".to_string(),
            "Katı hal batarya malzemelerinde 3- ve 4-fonon saçılma hesaplarının yüksek atom sayılarında $O(N^4)$ ölçeklenmesi darboğazını çözer.".to_string(),
            "Kristal simetri grubuna saygılı eşdeğişkin sinirsel operatör ile doğrusallaştırılmış fonon Boltzmann taşınım denklemini (BTE) doğrudan çözer.".to_string(),
            "DFT-BTE doğruluğunu $10^4\\times$ daha hızlı yakalayarak yüksek iyonik iletkenlikli üç yeni arjirodit fazını belirler.".to_string(),
        ));
    }

    // VII. Crypto
    if title.contains("HyperFold: Prover-Optimal Lattice Folding") {
        return Some((
            "HyperFold: Goldilocks asal halkaları üzerinde kuantum-sonrası güvenli ve $O(\\log N)$ doğrulamalı kafes katlama (lattice folding) protokolü.".to_string(),
            "Shor algoritmasına duyarlı eliptik eğri katlama şemalarının (Nova/HyperNova) yerine Goldilocks asalları ($p = 2^{64} - 2^{32} + 1$) üzerinde kurulan ring-SIS kafes katlama protokolü, $128$-bit kuantum-sonrası güvenlik, $14\\text{ KB}$ kanıt boyutu ve tüketici GPU'larında $3.9\\times$ daha hızlı RISC-V zkVM kanıtlama performansı sunar.".to_string(),
            "Mevcut eliptik eğri tabanlı IVC/katlama şemalarının kuantum saldırılarına açıklığını ve SHA-3/Keccak devrelerindeki ağır yerel-olmayan cisim aritmetiğini ortadan kaldırır.".to_string(),
            "$p = 2^{64} - 2^{32} + 1$ Goldilocks halkası üzerinde norm kontrollü ring-SIS taahhüt katlama şeması ve doğrulayıcı-optimal toplam kontrolü (sumcheck) inşa eder.".to_string(),
            "$128$-bit kuantum-sonrası güvenlik altında kanıt boyutunu $14\\text{ KB}$ seviyesinde tutar ve RISC-V zkVM kanıtlama hızını $3.9\\times$ artırır.".to_string(),
        ));
    }
    if title.contains("Single-Slot Finality under Sub-Sampling DAS") {
        return Some((
            "Eşik BLS imza toplama ağaçları ve PeerDAS veri örneklemesi altında tek-yuva kesinliği (Single-Slot Finality).".to_string(),
            "$10^6$ üstü doğrulayıcıya sahip BFT mutabakatında $12$ saniyelik tek yuvada kesinlik sağlamak için silme kodlamalı veri erişilebilirliği örneklemesi (PeerDAS) ile oransız cebirsel BLS imza birleştirme ağaçları birleştirildi; düğüm başına bant genişliği $4.5\\text{ MB/s}$ altında tutularak iki turlu kesinlik garanti edildi.".to_string(),
            "Milyon ölçekli doğrulayıcı kümelerinde tek yuvada (12 saniye) BFT mutabakat kesinliğini engelleyen imza trafiği ve dedikodu (gossip) darboğazını çözer.".to_string(),
            "PeerDAS veri erişilebilirliği alt-örneklemesini cebirsel sıçramalı (rateless) BLS eşik imza toplama ağaçlarıyla birleştirir.".to_string(),
            "Düğüm başına ağ trafiğini $4.5\\text{ MB/s}$ sınırının altında tutarak $12$ saniyelik tek yuvada iki turlu kesinliği kanıtlar.".to_string(),
        ));
    }
    if title.contains("Symbolic & SMT-Guided Equivalence Checking") {
        return Some((
            "EVM bayt kodu ile ZK-devre derleyicileri arasında sembolik ve SMT destekli bit-kesin eşdeğerlik doğrulaması.".to_string(),
            "zkSNARK devrelerindeki eksik kısıtlanmış aritmetik kapıları ve Solidity/Yul derleyici hatalarını yakalamak için geliştirilen SMT destekli ilişkisel doğrulayıcı, optimize edilmiş EVM bayt kodu ile Plonkish kısıt sistemleri arasındaki bit-kesin eşdeğerliği döngü-sınırlı sözleşmeler için polinom zamanda kanıtlar.".to_string(),
            "Sıfır-bilgi (ZK) derleyicilerindeki eksik kısıtlamalar ve EVM optimizasyon geçişlerindeki depolama örtüşmesi kaynaklı kritik protokol açıklarını hedef alır.".to_string(),
            "EVM yürütme semantiği ile Plonkish aritmetik devre kısıtlarını ortak bir ilişkisel Hoare mantığı ve SMT çözücüsüne indirger.".to_string(),
            "Döngü-sınırlı akıllı sözleşmelerde bayt kodu ile ZK devresi arasındaki bit-kesin eşdeğerliği otomatik olarak sertifikalandırır.".to_string(),
        ));
    }

    // VIII. Economics, Markets & Quantitative Finance
    if title.contains("Heterogeneous Agent Monetary Transmission") {
        return Some((
            "Kamu borcu vade duvarları altında heterojen ajanlı (HANK) parasal aktarım mekanizması ve mali baskınlık sınırları.".to_string(),
            "38 OECD ve gelişmekte olan ülke tahvil piyasası üzerinde içsel vade primli sürekli-zamanlı bir HANK modeli çözüldü; kısa vadeli borç çevirme oranının GSYH'nin $28\\%$'ini aştığı ekonomilerde $100\\text{ baz puanlık}$ faiz artışının mali baskınlık yayılımları nedeniyle dezenflasyon etkisini $42\\%$ zayıflattığı, ancak likidite çekici repo koridorlarıyla bu kaybın telafi edildiği gösterildi.".to_string(),
            "Yüksek kısa vadeli kamu borcu çevirme yükü altında merkez bankası faiz artışlarının vade primi ve mali bütçe kanalıyla dezenflasyonu nasıl zayıflattığını inceler.".to_string(),
            "İçsel getiri eğrisi primleri ve doğrusal-olmayan mali tepki fonksiyonları içeren sürekli-zamanlı heterojen ajanlı Yeni Keynesyen (HANK) modeli çözer.".to_string(),
            "Kısa vadeli borç yenileme duvarının GSYH'nin $28\\%$'ini geçtiği noktada parasal aktarımın $42\\%$ aşındığını ve sterilize repo koridorlarının gerekliliğini ortaya koyar.".to_string(),
        ));
    }
    if title.contains("Optimal Execution and Adverse Selection in Hawkes-Driven") {
        return Some((
            "Pürüzlü oynaklık (rough volatility) ve Hawkes süreçli limit emir defterlerinde optimal emir yürütme ve ters seçim.".to_string(),
            "Klasik Almgren-Chriss modelinin likidite kuruması anlarında kuyruk kaymasını (slippage) eksik tahmin etmesini aşmak için emir akışı çift değişkenli öz-uyarımlı Hawkes süreci ve kesirli Hurst üssü $H \\approx 0.12$ ile modellendi; kapalı-form Riccati yürütme çizelgeleri uygulama açığını (implementation shortfall) $19.4\\text{ baz puan}$ düşürür.".to_string(),
            "Elektronik piyasalarda yüksek frekanslı emir kümelenmesi ve pürüzlü oynaklık sırasında büyük kurumsal emirlerin maruz kaldığı ters seçim maliyetini minimize eder.".to_string(),
            "Karşılıklı uyarımlı iki değişkenli Hawkes nokta süreçlerini $H \\approx 0.12$ kesirli oynaklık çekirdeğiyle birleştirerek Riccati kontrol denklemlerini çözer.".to_string(),
            "Geleneksel TWAP/Almgren-Chriss çizelgelerine kıyasla gerçekleşen uygulama maliyetini ortalama $19.4\\text{ bps}$ azaltır.".to_string(),
        ));
    }
    if title.contains("Supply-Chain Network Topology and Pass-Through") {
        return Some((
            "Tedarik zinciri ağ topolojisi ve dezenflasyon dönemlerinde girdi-çıktı fiyat geçişkenliği asimetrileri.".to_string(),
            "$1.4\\times 10^6$ tedarikçi bağlantısını kapsayan firmalar-arası KDV fatura çizgeleri üzerinde yapılan parametrik-olmayan tahminde, yüksek Katz merkeziliğine sahip yukarı-akım oligopolistik darboğazların parasal sıkılaşma sonrasında tüketici fiyat istikrarını rekabetçi sektörlere kıyasla $2.6$ çeyrek geciktirdiği kanıtlandı.".to_string(),
            "Parasal sıkılaşma döngülerinde üretim ağı topolojisinin ve tedarikçi yoğunlaşmasının dezenflasyon hızını neden geciktirdiğini mikro verilerle analiz eder.".to_string(),
            "$1.4$ milyon firma-firma fatura bağlantısı üzerinde Katz ağ merkeziliği ve parametrik-olmayan girdi-çıktı fiyat katılığı tahmincisi uygular.".to_string(),
            "Merkezi tedarik düğümlerindeki marj katılığının aşağı-akım TÜFE dezenflasyonunu ortalama $2.6$ çeyrek geciktirdiğini ortaya koyar.".to_string(),
        ));
    }

    // IX. International Relations, Geopolitics & Strategy
    if title.contains("Chokepoint Geometries in Sub-2nm EUV Lithography") {
        return Some((
            "2nm altı EUV litografi ve yüksek bant genişlikli bellek (HBM) tedarik zincirlerinde darboğaz geometrisi.".to_string(),
            "Yalnızca nihai yapay zekâ hızlandırıcılarının FLOPS/mm² yoğunluğunu hedef alan ihracat kontrollerinin, yukarı-akım fotorezist kimyasalları, EUV pelikülleri ve gelişmiş paketleme (CoWoS-L) tek-nokta bağımlılıklarını gözden kaçırdığı; 140 üretim katmanlı ağ modelinde plaka-düzeyi metroloji kısıtlarının sınır küme kurulumunu fabrika ekipmanı ambargolarından $3.2\\times$ daha sıkı sınırladığı gösterildi.".to_string(),
            "Yarı iletken ihracat kontrollerinde hesaplama gücü eşiklerinin tedarik zincirindeki kimyasal ve gelişmiş paketleme darboğazlarıyla nasıl etkileştiğini inceler.".to_string(),
            "140 yarı iletken üretim, litografi kimyasalı, EUV pelikül ve CoWoS-L paketleme katmanı üzerinde girdi-çıktı darboğaz çizgesi kurar.".to_string(),
            "Metroloji ve ileri paketleme darboğazlarının sınır ölçekli YZ veri merkezi kurulumlarını ekipman kısıtlarından $3.2\\times$ daha güçlü biçimde belirlediğini gösterir.".to_string(),
        ));
    }
    if title.contains("Attritional Cost-Exchange Ratios of Autonomous Loitering") {
        return Some((
            "Çok katmanlı hava savunmasına karşı otonom dolanan mühimmat sürülerinin yıpratma ve maliyet-değişim oranları.".to_string(),
            "Önleyici füze ile hedef birim maliyet oranının $25:1$'i aşması doygunluk salvoları altında yapısal mühimmat derinliği tükenmesine yol açmaktadır; nicel salvo modellemesi, kısa menzilli yönlendirilmiş enerji sistemleri ile düşük maliyetli akustik/RF sensör ağlarının entegrasyonunun dakikada $180\\text{ iz}$ yoğunluğuna kadar maliyet-değişim dengesini savunma lehine çevirdiğini göstermektedir.".to_string(),
            "Düşük maliyetli otonom İHA/mühimmat sürülerinin geleneksel karadan-havaya füze (SAM) bataryalarını ekonomik ve lojistik olarak tüketmesi sorununu analiz eder.".to_string(),
            "Stokastik salvo-kesişme simülasyonu ile kinetik önleyiciler, yönlendirilmiş enerji silahları ve dağıtık pasif RF/akustik sensör ağlarını birlikte modeller.".to_string(),
            "Katmanlı hibrit savunma mimarisinin dakikada $180$ hedefe kadar birim önleme maliyetini tersine çevirerek mühimmat tükenmesini önlediğini kanıtlar.".to_string(),
        ));
    }
    if title.contains("Subsea HVDC Interconnectors, Critical Mineral Corridors") {
        return Some((
            "Denizaltı HVDC enterkonnektörleri, kritik mineral koridorları ve Orta Koridor şebeke egemenliği.".to_string(),
            "Karadeniz, Kafkasya ve Doğu Akdeniz üzerinden geçen kıtalararası yüksek gerilim doğru akım (HVDC) kabloları ve nadir toprak elementleri işleme koridorlarının bölgesel caydırıcılığı nasıl yeniden şekillendirdiği incelendi; oyun-kuramsal pazarlık analizi, çok-düğümlü transit merkezlerinin kış zirve yük senaryolarında tek-tedarikçi zorlama kaldıracını $54\\%$ azalttığını kanıtlar.".to_string(),
            "Sınır-aşan elektrik iletim hatları ve kritik mineral tedarik koridorlarının enerji güvenliği ile jeopolitik pazarlık gücüne etkisini inceler.".to_string(),
            "Çok-düğümlü enerji ve lojistik şebekeleri üzerinde kış tepe yükü stres testleri ve Nash-Shapley pazarlık gücü endeksleri hesaplar.".to_string(),
            "Orta Koridor ve denizaltı HVDC bağlantılarının tekil tedarikçi kesinti şantajını $54\\%$ oranında zayıflattığını ortaya koyar.".to_string(),
        ));
    }

    // X. Philosophy of Science, Decision Theory & Cognition
    if title.contains("Imprecise Probabilities, Dutch-Book Coherence") {
        return Some((
            "Ciddi model yanlış-belirtimi altında kesin-olmayan olasılıklar (imprecise probabilities), Dutch-Book tutarlılığı ve epistemik tevazu.".to_string(),
            "Klasik Bayesçi koşullandırma, ajanın önsel dağılım desteği gerçek veri-üretim sürecini dışladığında yanlış sınır hipotezlerine aşırı özgüvenle yakınsar; $\\alpha$-ıraksama güncellemeleri altında dışbükey inanç kümeleri (credal sets) için kanıtlanan temsil teoremi, dinamik tutarlılığı korurken yapısal model hatasının asimptotik tespitini garanti eder.".to_string(),
            "Standart Bayesçi öğrenmenin yanlış tanımlanmış (misspecified) modellerde yanlış hipotezlere aşırı kesinlikle kilitlenmesi problemini ele alır.".to_string(),
            "Dışbükey olasılık kümeleri (credal sets) üzerinde $\\alpha$-ıraksama tabanlı genelleştirilmiş güncelleme kuralları ve Dutch-Book tutarlılık teoremi kurar.".to_string(),
            "Dinamik tutarlılıktan ödün vermeden yapısal model hatasını asimptotik olarak yakalayan epistemik tevazu sınırlarını kanıtlar.".to_string(),
        ));
    }
    if title.contains("Coarse-Graining and Causal Emergence") {
        return Some((
            "Çok ölçekli Markov battaniyelerinde kaba-ölçekleme (coarse-graining) ve nedensel beliriş (causal emergence).".to_string(),
            "Bir makro-durum değişkeninin altta yatan mikro-dinamiklerden ne zaman daha yüksek nedensel öngörü gücüne sahip olduğu sorusu, hiyerarşik Markov battaniyeleri üzerinde müdahaleci bilgi kuramı ve renormalizasyon grubu akışlarıyla çözüldü; dejenere mikro-gürültü sönümlenmesi sayesinde makro-ölçek efektif bilginin $EI(M) > EI(\\mu)$ olduğu tam eşik türetildi.".to_string(),
            "Karmaşık biyolojik ve fiziksel sistemlerde üst-düzey makro açıklamaların mikro-durumlara kıyasla ne zaman indirgenemez nedensel güç kazandığını biçimselleştirir.".to_string(),
            "Hiyerarşik Markov battaniyeleri üzerinde Judea Pearl'ün müdahale (do-calculus) operatörlerini renormalizasyon grubu kaba-ölçeklemesiyle birleştirir.".to_string(),
            "Makro-ölçek efektif bilginin ($EI(M)$) mikro-ölçeği ($EI(\\mu)$) aştığı analitik faz sınırını türetir.".to_string(),
        ));
    }
    if title.contains("Compositional Generalization Limits in Connectionist") {
        return Some((
            "Bağlantıcı (connectionist) mimarilerde bileşimsel genelleme sınırları ve sembolik program tümevarımı karşılaştırması.".to_string(),
            "Bilişsel sistematiklik ve üretkenlik için gereken cebirsel rol-değer bağımsızlığının, standart otoregresif dizi modellerinde yalnızca eğitim dışbükey zarfı içinde yaklaşıklandığı; minimum açıklama uzunluğu (MDL) tabanlı Bayesçi program öğreniciler ile dönüştürücü (transformer) durum-izleme devreleri kıyaslandığında $d \\ge 7$ özyineleme derinliğinde keskin bir faz geçişi yaşandığı gösterildi.".to_string(),
            "Sinir ağlarının eğitim dağılımı dışındaki (OOD) özyinelemeli ve bileşimsel kuralları neden belirli bir derinlikten sonra genelleyemediğini inceler.".to_string(),
            "MDL tabanlı sembolik Bayesçi program tümevarımını dönüştürücü (transformer) dikkat devrelerinin durum izleme kapasitesiyle biçimsel olarak karşılaştırır.".to_string(),
            "Dağılım-dışı özyineleme derinliği $d \\ge 7$ olduğunda otoregresif devrelerde keskin bir doğruluk çöküşü (faz geçişi) gerçekleştiğini kanıtlar.".to_string(),
        ));
    }

    None
}
