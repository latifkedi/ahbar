/* Ahbar — client application ("akademik broadsheet" edition).
   - 10 fields (I – X); split per-language payloads: boot.js pre-fetches the *lite* JSON
     (data/latest.<lang>.lite.json, no Layer-2 detail); the full payload loads on demand
     (detail page, compare, export, first search keystroke).
   - Zero frameworks, zero CDNs, CSP script-src/style-src 'self' (no inline script or style
     attributes; runtime config comes from data-* attributes on the app.js <script> tag).
   - Native MathML (latexToMathml) for inline $...$ and $$...$$.
   - Front page: "Bugün 5 dakikada" (lead + 2 seconds + 4 briefs), tally strip, Fihrist (I – X), then the
     top 3 dispatches of each field in newspaper columns; ?all=1 lists everything.
   - Keyboard: / search · ? help · Ctrl/⌘K palette · j/k · Enter · o · s · c · r · Esc.
   - Dialogs trap focus and return it to the opener. Compare tray (?cmp=), shareable shelf
     (?s=), Wayback links (URL-encoded), plain-text edition (k/ and k/en/). */

(function () {
  "use strict";

  var AREAS = [
    {
      slug: "cs",
      numeral: "I",
      en: "Computer Science & Software",
      tr: "Bilgisayar Bilimi & Yazılım",
      desc_en: "Languages, compilers, distributed systems, databases, formal verification and open-source software.",
      desc_tr: "Programlama dilleri, derleyiciler, dağıtık sistemler, veritabanları, biçimsel doğrulama ve açık kaynak.",
      tags: ["compilers", "distributed-systems", "databases", "rust", "algorithms", "software-architecture", "formal-proofs", "open-source"]
    },
    {
      slug: "ai",
      numeral: "II",
      en: "AI & Machine Learning",
      tr: "Yapay Zekâ & Makine Öğrenmesi",
      desc_en: "Large language models, autonomous agents, statistical learning theory, computer vision, robotics and inference.",
      desc_tr: "Büyük dil modelleri, otonom ajanlar, öğrenme kuramı, bilgisayarlı görü, robotik ve çıkarım motorları.",
      tags: ["llm", "agents", "ml-theory", "inference", "open-weights", "rag", "computer-vision", "robotics", "reinforcement-learning"]
    },
    {
      slug: "math",
      numeral: "III",
      en: "Mathematics & Formal Sciences",
      tr: "Matematik & Biçimsel Bilimler",
      desc_en: "Number theory, combinatorics, logic, formal proof assistants (Lean 4 / Rocq), algebra and analysis.",
      desc_tr: "Sayılar kuramı, kombinatorik, mantık, biçimsel kanıt asistanları (Lean 4 / Rocq), cebir ve analiz.",
      tags: ["number-theory", "combinatorics", "formal-proofs", "analysis-pde", "algebra-geometry", "probability-stats", "logic"]
    },
    {
      slug: "physics",
      numeral: "IV",
      en: "Physics, Quantum & Space",
      tr: "Fizik, Kuantum & Uzay",
      desc_en: "Quantum computing, condensed matter, astrophysics, high-energy theory and optics.",
      desc_tr: "Kuantum hesaplama, yoğun madde, astrofizik, yüksek enerji kuramı ve optik/fotonik.",
      tags: ["quantum-computing", "quantum-physics", "condensed-matter", "high-energy", "astrophysics", "optics-photonics"]
    },
    {
      slug: "systems",
      numeral: "V",
      en: "Systems, Hardware & Security",
      tr: "Sistem, Donanım & Siber Güvenlik",
      desc_en: "Operating systems, kernels, semiconductors, computer architecture, networking and InfoSec.",
      desc_tr: "İşletim sistemleri, çekirdek, yarı iletkenler, bilgisayar mimarisi, ağ protokolleri ve siber güvenlik.",
      tags: ["kernel-os", "computer-architecture", "semiconductors", "infosec", "networking", "performance"]
    },
    {
      slug: "bio",
      numeral: "VI",
      en: "Biotech, Medicine & Materials",
      tr: "Biyoteknoloji, Tıp & Malzeme Bilimi",
      desc_en: "Bioinformatics, computational neuroscience, genomics, protein design, materials science and clean tech.",
      desc_tr: "Biyoinformatik, hesaplamalı sinirbilim, genomik, protein tasarımı, malzeme bilimi ve temiz enerji.",
      tags: ["bioinformatics", "genomics-proteins", "neuroscience", "materials-science", "clean-tech"]
    },
    {
      slug: "crypto",
      numeral: "VII",
      en: "Cryptography, Web3 & Protocols",
      tr: "Kriptografi, Web3 & Dağıtık Protokoller",
      desc_en: "Zero-knowledge proofs, post-quantum cryptography, consensus protocols, smart contract security and MEV.",
      desc_tr: "Sıfır-bilgi kanıtları (ZKP), kuantum-sonrası kriptografi, mutabakat protokolleri ve akıllı sözleşme güvenliği.",
      tags: ["zkp", "cryptography", "post-quantum", "consensus", "smart-contracts"]
    },
    {
      slug: "econ",
      numeral: "VIII",
      en: "Economics, Markets & Quantitative Finance",
      tr: "Ekonomi, Finans & Makro Analiz",
      desc_en: "Macroeconomics, monetary policy, econometrics, quantitative finance, market design and industrial organization.",
      desc_tr: "Makroekonomi, para politikası, ekonometri, kantitatif finans, piyasa tasarımı ve sanayi iktisadı.",
      tags: ["macroeconomics", "monetary-policy", "quant-finance", "econometrics", "market-design", "trade-industry"]
    },
    {
      slug: "geopolitics",
      numeral: "IX",
      en: "International Relations, Geopolitics & Strategy",
      tr: "Uluslararası İlişkiler, Jeopolitik & Strateji",
      desc_en: "Grand strategy, technology & semiconductor policy, defense analysis, energy security and international law.",
      desc_tr: "Küresel strateji, teknoloji ve çip jeopolitiği, savunma analizi, enerji güvenliği ve uluslararası hukuk.",
      tags: ["geopolitics", "tech-policy", "defense-strategy", "energy-security", "international-law", "cyber-statecraft"]
    },
    {
      slug: "philosophy",
      numeral: "X",
      en: "Philosophy of Science, Decision Theory & Cognition",
      tr: "Bilim Felsefesi, Karar Kuramı & Bilişsel Bilimler",
      desc_en: "Philosophy of science, formal epistemology, decision & game theory, cognitive science and complex systems.",
      desc_tr: "Bilim felsefesi, biçimsel epistemoloji, karar ve oyun kuramı, bilişsel bilimler ve karmaşık sistemler.",
      tags: ["philosophy-of-science", "epistemology", "decision-theory", "cognitive-science", "complex-systems", "ai-ethics"]
    }
  ];

  var T = {
    tr: {
      notices: {
        "issue-invalid": { title: "Bu sayı adresi geçersiz", text: function () { return "Adresteki tarih YYYY-AA-GG biçiminde gerçek bir gün olmalı. Bağlantı eksik kopyalanmış olabilir."; } },
        "issue-missing": { title: "Bu tarihte sayı yok", text: function (day) { return day + " için yayımlanmış bir sayı bulunamadı."; } },
        "issue-failed": { title: "Sayı yüklenemedi", text: function (day) { return (day ? day + " sayısı" : "Sayı") + " şu an alınamadı. Bağlantını kontrol edip yeniden dene."; } },
        "item-missing": { title: "Bu kayıt sayıda yok", text: function (day) { return "Bağlantıdaki kayıt " + day + " sayısında bulunamadı; sayı sonradan yeniden derlenmiş olabilir."; } }
      },
      retry: "Yeniden dene",
      goLatest: "Son sayıya geç",
      noticeAll: function (day) { return day + " sayısının tüm kayıtları"; },
      oldIssue: function (day) { return day + " tarihli eski bir sayıyı okuyorsun."; },
      langFail: "Diğer dildeki baskı şu an yüklenemedi.",
      hero: "Bilim, mühendislik, ekonomi ve stratejide günün öne çıkanları",
      tryLbl: "Dene:",
      tryQs: ["llm", "rust", "zkp", "quantum", "lean 4", "monetary-policy", "geopolitics", "epistemology"],
      fxHead: "Fihrist",
      fxNote: function (a, t) { return a + " alan, " + t + " etiket"; },
      seeAreaAll: function (cnt) { return "Alanın tüm " + cnt + " kaydı →"; },
      seeFullList: function (cnt) { return "Tüm " + cnt + " kaydı tek listede gör →"; },
      allDispatchesTitle: "Tüm kayıtlar",
      allAreas: "← Ön sayfa",
      sideHead: "Fihrist",
      saved: "Kaydedilenler",
      emailPrev: "E-posta örneği ↗",
      emailHref: "data/sample-email-tr.html",
      staticHref: "k/",
      staticLbl: "Düz metin baskı (k/)",
      follow: "Takip et",
      menu: "Menü",
      toTop: "Başa dön",
      subscribe: "Abone ol",
      rand: "Rastgele kayıt",
      langBtn: "EN",
      langTitle: "Switch to English",
      ph: "Bültende ara",
      filterBtn: function (n) { return "Süz" + (n ? " (" + n + ")" : ""); },
      hasCode: "Açık kodlu",
      papersOnly: "Yalnız makale",
      discussed: "Tartışılanlar",
      sortLbl: "Sırala:",
      sorts: {
        score: "Öneme göre",
        community: "Topluluk ilgisine göre",
        source: "Kaynağa göre"
      },
      count: function (n, t) { return n + " / " + t + " kayıt"; },
      empty: "Seçili süzgeçlerle eşleşen kayıt bulunamadı.",
      clear: "Süzgeçleri temizle",
      topPickBadge: "Seçki",
      paperBadge: "Makale",
      codeBadge: "Kod",
      analysis: "Ayrıntı",
      sourceExt: "Kaynak ↗",
      archiveLbl: "Arşiv",
      cmpBtn: "Karşılaştır",
      cmpOn: "✓ Karşılaştırmada",
      cmpGo: function (n) { return "Karşılaştır (" + n + ")"; },
      cmpClear: "Temizle",
      cmpTitle: "Yan yana karşılaştırma",
      cmpRemove: "Kaldır",
      cmpRows: {
        area: "Alan",
        summary: "Özet",
        problem: "Problem",
        method: "Yöntem",
        findings: "Bulgular",
        source: "Kaynak ve yazarlar",
        links: "Bağlantılar",
        tags: "Etiketler"
      },
      shareShelfBtn: "Paylaşılabilir bağlantı kopyala (?s=…)",
      shareShelfCopied: "✓ Paylaşım bağlantısı kopyalandı",
      saveShort: "Kaydet",
      savedShort: "Kaydedildi",
      saveTip: "Okuma listesine kaydet (s)",
      savedEmpty: "Henüz kaydedilmiş bir haber yok. Herhangi bir kayıttaki ☆ düğmesiyle veya s tuşuyla buraya ekleyip Markdown (.md), BibTeX (.bib) ya da paylaşılabilir bağlantı (?s=…) olarak dışa aktarabilirsin.",
      backArea: "← Bu alandaki tüm kayıtlar",
      origTitle: "Özgün başlık",
      authorsLbl: "Yazarlar",
      openSource: "Birincil kaynağı aç",
      openCode: "Kod deposu",
      openArchive: "Wayback arşivi",
      copyBib: "BibTeX kopyala",
      copyMd: "Markdown kopyala",
      copied: "✓ Kopyalandı",
      audioBriefBtn: "Sesli bülten",
      audioPlaying: "Okunuyor",
      audioPaused: "Duraklatıldı",
      citationsLbl: "Atıf",
      influentialLbl: "etkili",
      institutionsLbl: "Kurumlar",
      sec1: "Problem ve bağlam",
      sec2: "Yöntem",
      sec3: "Bulgular ve ödünleşimler",
      absHead: "Özgün özet (abstract)",
      clusteredHead: "Diğer kaynaklar ve tartışmalar",
      relatedHead: "Bu sayıdaki ilgili kayıtlar",
      footText: function (date, sources) {
        return "Otonom günlük bilim ve teknoloji bülteni. Son derleme <b>" + date + "</b>; <b>" + sources + "</b> birincil kaynak tarandı. Yapay zekâ ile özetlenemeyen kayıtlar “otomatik çıkarım” diye işaretlenir. <a href=\"data/health.json\">Kaynak sağlığı ↗</a>";
      },
      expLbl: "Kaydedilenleri dışa aktar",
      kbFoot: "<kbd>/</kbd> ara · <kbd>Ctrl K</kbd> komutlar · <kbd>j</kbd>/<kbd>k</kbd> gez · <kbd>Enter</kbd> aç · <kbd>s</kbd> kaydet · <kbd>c</kbd> karşılaştır · <kbd>?</kbd> tüm kısayollar",
      palPh: "Bir kayda, alana, #etikete ya da komuta git…",
      palNone: "Eşleşen sonuç yok",
      gArea: "Alanlar (I – X)",
      gRec: "Kayıtlar",
      kbShort: "Kısayollar",
      kbTitle: "Klavye kısayolları",
      keys: [
        ["/", "Arama kutusuna odaklan"],
        ["Ctrl K · ⌘ K", "Komut paletini aç"],
        ["j · k", "Sonraki · önceki kayıt"],
        ["Enter", "Seçili kaydın ayrıntısını aç"],
        ["o", "Birincil kaynağı yeni sekmede aç"],
        ["s", "Seçili kaydı kaydet / çıkar"],
        ["c", "Seçili kaydı karşılaştırmaya ekle / çıkar"],
        ["r", "Rastgele bir kayda git"],
        ["?", "Bu yardımı aç"],
        ["Esc", "Aramayı temizle, ön sayfaya dön ya da pencereyi kapat"]
      ],
      logoLbl: "Ahbar — ön sayfa",
      actsLbl: "Araçlar",
      skip: "İçeriğe geç",
      searchLbl: "Bülten kayıtlarında ara",
      issueLbl: function (n) { return "Sayı " + n; },
      edition: function (type) { return type === "weekend" ? "Hafta sonu baskısı" : "Günlük baskı"; },
      weekendShort: "hafta sonu",
      frontHead: "Bugün 5 dakikada",
      frontNote: function (n) { return n + " kayıt, her alandan en çok bir tane"; },
      tally: function (scanned, sources, n, picks) {
        return "<span><b>" + scanned.toLocaleString("tr-TR") + "</b> kayıt tarandı</span><span><b>" + sources + "</b> birincil kaynak</span><span><b>" + n + "</b> kayıt seçildi</span><span><b>" + picks + "</b> seçki</span><span>her gün yenilenir</span>";
      },
      recCount: function (n) { return n + " kayıt"; },
      extractive: "otomatik çıkarım",
      inEnglish: "İngilizce özgün metin",
      extractiveNote: "Bu kayıt yapay zekâ ile özetlenmedi. Metin, kaynağın ilk cümlelerinden otomatik çıkarıldı.",
      noSummaryNote: "Bu kayıt için özet yok. İçerik için birincil kaynağı aç.",
      qualityLlm: function (n, total) { return "Yapay zekâ özeti: <b>" + n + "/" + total + "</b>"; },
      qualityTr: function (n, total) { return "Türkçe metin: <b>" + n + "/" + total + "</b>"; },
      extractiveTip: "Bu özet yapay zekâ ile yazılmadı; kaynağın ilk cümlelerinden otomatik çıkarıldı.",
      unsaveTip: "Okuma listesinden çıkar (s)",
      savedAnn: "Okuma listesine eklendi",
      unsavedAnn: "Okuma listesinden çıkarıldı",
      techLbl: "Teknik mekanizma",
      loadingDetail: "Ayrıntı yükleniyor…",
      removeTag: function (tg) { return "#" + tg + " süzgecini kaldır"; },
      issuePick: "Sayı seç",
      filterTitle: "Kayıtları süz",
      tagsHead: "Etiketler",
      emptyTitle: "Bu sayıda eşleşme yok",
      searching: "Tam metinde aranıyor…",
      emptyQuery: function (qHtml) { return "“" + qHtml + "” için bu sayıda kayıt bulunamadı. Yazımı değiştirmeyi, tek bir terim denemeyi ya da süzgeçleri kaldırmayı dene."; },
      clearSearch: "Aramayı temizle",
      searchHint: "İpucu: #etiket · yazar:ad · alan:ai · is:paper · is:code",
      discussion: "Tartışma",
      scoreLbl: "Puan",
      noveltyLbl: "Yenilik",
      rigorLbl: "Titizlik",
      pointsLbl: "Topluluk",
      crossLbl: "Kaynak kümesi",
      subInvalid: "Geçerli bir e-posta adresi yaz.",
      subSent: "Neredeyse tamam: onay bağlantısı için gelen kutunu kontrol et.",
      subFail: "İstek gönderilemedi, abonelik oluşmadı. Biraz sonra yeniden dene.",
      subSaved: "Tercihlerin kaydedildi.",
      subKnown: "Bu adres zaten abone. Tercihleri değiştirmek için bültendeki bağlantıyı kullan.",
      subPending: "İsteğin kaydedildi ama onay e-postası henüz gönderilemedi.",
      subForwarded: "İstek forma iletildi. Sonucu bu sayfadan göremiyoruz.",
      subTitle: "Günlük e-posta bülteni",
      subOffTitle: "Yeni sayıları izle",
      subOff: "E-posta aboneliği şu an kapalı. Her yeni sayı bu RSS/Atom adresinde yayımlanır; adresi okuyucu uygulamana ekle.",
      subOffAreas: "Yalnız bir alanı izlemek istersen:",
      copyFeed: "Adresi kopyala",
      close: "Kapat",
      unsubTitle: "Abonelikten çık",
      unsubGo: "Abonelikten çık",
      unsub: {
        off: function (em) { return "Bu sayfa aboneliği sonlandıramıyor, hiçbir şey değişmedi. " + (em ? em + " adresini" : "Adresini") + " listeden çıkarmak için bülten e-postasının altındaki abonelikten çıkma bağlantısını kullan. E-postada böyle bir bağlantı yoksa onu istenmeyen posta olarak işaretle."; },
        ask: function (em) { return em + " adresi günlük bülten listesinden çıkarılacak."; },
        wait: function () { return "İstek gönderiliyor…"; },
        done: function (em) { return em + " listeden çıkarıldı. Artık bülten gelmeyecek."; },
        invalid: function () { return "Bağlantı geçersiz ya da eksik, hiçbir şey değişmedi. Son bülten e-postasındaki çıkış bağlantısını aç."; },
        fail: function () { return "Sunucudan onay alınamadı, aboneliğin sürüyor olabilir. Yeniden dene."; }
      },
      themeToDark: "Koyu temaya geç",
      themeToLight: "Açık temaya geç",
      colophon: "Ahbar · sıfır çerez · sıfır izleyici · sıfır harici kaynak · içerik yapay zekâ destekli otomatik seçki"
    },
    en: {
      notices: {
        "issue-invalid": { title: "This issue address is not valid", text: function () { return "The date in the address must be a real day written as YYYY-MM-DD. The link may have been cut off."; } },
        "issue-missing": { title: "No issue on this date", text: function (day) { return "Nothing was published for " + day + "."; } },
        "issue-failed": { title: "Issue could not be loaded", text: function (day) { return (day ? "The issue of " + day : "The issue") + " could not be fetched. Check your connection and try again."; } },
        "item-missing": { title: "This dispatch is not in the issue", text: function (day) { return "The linked dispatch was not found in the issue of " + day + "; the issue may have been rebuilt since."; } }
      },
      retry: "Try again",
      goLatest: "Go to the latest issue",
      noticeAll: function (day) { return "All dispatches of " + day; },
      oldIssue: function (day) { return "You are reading an older issue, from " + day + "."; },
      langFail: "The other language edition could not be loaded.",
      hero: "The day’s highlights in science, engineering, economics and strategy",
      tryLbl: "Try:",
      tryQs: ["llm", "rust", "zkp", "quantum", "lean 4", "monetary-policy", "geopolitics", "epistemology"],
      fxHead: "Index",
      fxNote: function (a, t) { return a + " fields, " + t + " tags"; },
      seeAreaAll: function (cnt) { return "All " + cnt + " in this field →"; },
      seeFullList: function (cnt) { return "See all " + cnt + " dispatches in one list →"; },
      allDispatchesTitle: "All dispatches",
      allAreas: "← Front page",
      sideHead: "Index",
      saved: "Saved",
      emailPrev: "Sample email ↗",
      emailHref: "data/sample-email-en.html",
      staticHref: "k/en/",
      staticLbl: "Plain-text edition (k/)",
      follow: "Follow",
      menu: "Menu",
      toTop: "Back to top",
      subscribe: "Subscribe",
      rand: "Random dispatch",
      langBtn: "TR",
      langTitle: "Türkçeye geç",
      ph: "Search dispatches",
      filterBtn: function (n) { return "Filter" + (n ? " (" + n + ")" : ""); },
      hasCode: "Has code",
      papersOnly: "Papers only",
      discussed: "Discussed",
      sortLbl: "Sort:",
      sorts: {
        score: "By importance",
        community: "By community",
        source: "By source"
      },
      count: function (n, t) { return n + " / " + t + " dispatches"; },
      empty: "No dispatches match the active filters.",
      clear: "Clear filters",
      topPickBadge: "Top pick",
      paperBadge: "Paper",
      codeBadge: "Code",
      analysis: "Details",
      sourceExt: "Source ↗",
      archiveLbl: "Archive",
      cmpBtn: "Compare",
      cmpOn: "✓ In comparison",
      cmpGo: function (n) { return "Compare (" + n + ")"; },
      cmpClear: "Clear",
      cmpTitle: "Side by side",
      cmpRemove: "Remove",
      cmpRows: {
        area: "Field",
        summary: "Summary",
        problem: "Problem",
        method: "Method",
        findings: "Findings",
        source: "Source and authors",
        links: "Links",
        tags: "Tags"
      },
      shareShelfBtn: "Copy shareable link (?s=…)",
      shareShelfCopied: "✓ Shareable URL copied",
      saveShort: "Save",
      savedShort: "Saved",
      saveTip: "Save to reading list (s)",
      savedEmpty: "Nothing saved yet. Click ☆ or press s on any dispatch to keep it here for Markdown (.md), BibTeX (.bib), or shareable URL (?s=…) export.",
      backArea: "← All dispatches in this area",
      origTitle: "Original title",
      authorsLbl: "Authors",
      openSource: "Open primary source",
      openCode: "Code repository",
      openArchive: "Wayback archive",
      copyBib: "Copy BibTeX",
      copyMd: "Copy Markdown",
      copied: "✓ Copied",
      audioBriefBtn: "Audio brief",
      audioPlaying: "Playing",
      audioPaused: "Paused",
      citationsLbl: "Citations",
      influentialLbl: "influential",
      institutionsLbl: "Affiliations",
      sec1: "Problem and context",
      sec2: "Method",
      sec3: "Findings and trade-offs",
      absHead: "Original abstract",
      clusteredHead: "Other sources and discussions",
      relatedHead: "Related in this issue",
      footText: function (date, sources) {
        return "Autonomous daily science and technology digest. Last built <b>" + date + "</b> across <b>" + sources + "</b> primary sources. Dispatches that could not be summarized by AI are marked “extractive”. <a href=\"data/health.json\">Source health ↗</a>";
      },
      expLbl: "Export saved",
      kbFoot: "<kbd>/</kbd> search · <kbd>Ctrl K</kbd> commands · <kbd>j</kbd>/<kbd>k</kbd> move · <kbd>Enter</kbd> open · <kbd>s</kbd> save · <kbd>c</kbd> compare · <kbd>?</kbd> all shortcuts",
      palPh: "Jump to a dispatch, area, #tag, or command…",
      palNone: "Nothing matches",
      gArea: "Areas (I – X)",
      gRec: "Dispatches",
      kbShort: "Shortcuts",
      kbTitle: "Keyboard shortcuts",
      keys: [
        ["/", "Focus the search box"],
        ["Ctrl K · ⌘ K", "Open the command palette"],
        ["j · k", "Next · previous dispatch"],
        ["Enter", "Open the selected dispatch"],
        ["o", "Open the primary source in a new tab"],
        ["s", "Save / unsave the selected dispatch"],
        ["c", "Add / remove the selected dispatch from comparison"],
        ["r", "Jump to a random dispatch"],
        ["?", "Open this help"],
        ["Esc", "Clear search, return to the front page or close a dialog"]
      ],
      logoLbl: "Ahbar — front page",
      actsLbl: "Tools",
      skip: "Skip to content",
      searchLbl: "Search dispatches",
      issueLbl: function (n) { return "Issue " + n; },
      edition: function (type) { return type === "weekend" ? "Weekend edition" : "Daily edition"; },
      weekendShort: "weekend",
      frontHead: "Today in 5 minutes",
      frontNote: function (n) { return n + (n === 1 ? " dispatch" : " dispatches") + ", at most one per field"; },
      tally: function (scanned, sources, n, picks) {
        return "<span><b>" + scanned.toLocaleString("en-GB") + "</b> items scanned</span><span><b>" + sources + "</b> primary sources</span><span><b>" + n + "</b> selected</span><span><b>" + picks + "</b> top picks</span><span>updated daily</span>";
      },
      recCount: function (n) { return n + (n === 1 ? " dispatch" : " dispatches"); },
      extractive: "extractive",
      inEnglish: "English original",
      extractiveNote: "This dispatch was not summarized by AI. The text was taken automatically from the source's opening sentences.",
      noSummaryNote: "There is no summary for this dispatch. Open the primary source to read it.",
      qualityLlm: function (n, total) { return "AI summaries: <b>" + n + "/" + total + "</b>"; },
      qualityTr: function (n, total) { return "Turkish text: <b>" + n + "/" + total + "</b>"; },
      extractiveTip: "This summary was not written by the language model; it was extracted automatically from the source's opening sentences.",
      unsaveTip: "Remove from reading list (s)",
      savedAnn: "Added to reading list",
      unsavedAnn: "Removed from reading list",
      techLbl: "Technical mechanism",
      loadingDetail: "Loading details…",
      removeTag: function (tg) { return "Remove #" + tg + " filter"; },
      issuePick: "Choose issue",
      filterTitle: "Filter dispatches",
      tagsHead: "Tags",
      emptyTitle: "No matches in this issue",
      searching: "Searching the full text…",
      emptyQuery: function (qHtml) { return "Nothing in this issue matches “" + qHtml + "”. Try another spelling, a single term, or remove filters."; },
      clearSearch: "Clear search",
      searchHint: "Tip: #tag · author:name · area:ai · is:paper · is:code",
      discussion: "Discussion",
      scoreLbl: "Score",
      noveltyLbl: "Novelty",
      rigorLbl: "Rigor",
      pointsLbl: "Community",
      crossLbl: "Source cluster",
      subInvalid: "Please enter a valid email address.",
      subSent: "Almost done: check your inbox for the confirmation link.",
      subFail: "The request did not go through and no subscription was created. Try again shortly.",
      subSaved: "Your preferences are saved.",
      subKnown: "This address is already subscribed. Use the link in the newsletter to change preferences.",
      subPending: "Your request is recorded, but the confirmation e-mail could not be sent yet.",
      subForwarded: "The request was passed to the form. This page cannot see the result.",
      subTitle: "Daily e-mail newsletter",
      subOffTitle: "Follow new issues",
      subOff: "E-mail subscription is closed right now. Every new issue appears at this RSS/Atom address; add it to your reader app.",
      subOffAreas: "To follow a single field:",
      copyFeed: "Copy address",
      close: "Close",
      unsubTitle: "Unsubscribe",
      unsubGo: "Unsubscribe",
      unsub: {
        off: function (em) { return "This page cannot end the subscription, and nothing has changed. To remove " + (em || "your address") + " from the list, use the unsubscribe link at the bottom of a newsletter e-mail. If the e-mail has no such link, mark it as spam."; },
        ask: function (em) { return em + " will be removed from the daily newsletter."; },
        wait: function () { return "Sending the request…"; },
        done: function (em) { return em + " has been removed. No more newsletters will be sent."; },
        invalid: function () { return "The link is invalid or incomplete, and nothing has changed. Open the unsubscribe link in your latest newsletter."; },
        fail: function () { return "The server did not confirm, so you may still be subscribed. Try again."; }
      },
      themeToDark: "Switch to dark theme",
      themeToLight: "Switch to light theme",
      colophon: "Ahbar · no cookies · no trackers · no third-party assets · AI-assisted automated selection"
    }
  };

  // Short field labels (mirrors ahbar_shared::Area::short_label)
  var SHORT = {
    cs: ["Yazılım", "CS"], ai: ["YZ", "AI"], math: ["Matematik", "Math"], physics: ["Fizik", "Physics"],
    systems: ["Sistem", "Systems"], bio: ["Biyo", "Bio"], crypto: ["Kripto", "Crypto"], econ: ["Ekonomi", "Econ"],
    geopolitics: ["Jeopolitik", "IR & Geo"], philosophy: ["Felsefe", "Phil & Cog"]
  };
  AREAS.forEach(function (a) {
    if (SHORT[a.slug]) {
      a.short_tr = SHORT[a.slug][0];
      a.short_en = SHORT[a.slug][1];
    }
    if (a.slug === "systems") {
      a.tr = "Sistem, Donanım & Tüketici Teknolojisi";
      a.en = "Systems, Hardware & Applied Tech";
    }
  });

  // --- Pure helpers -----------------------------------------------------------------
  // Issue dates end up in a file path (data/issues/<date>…), so only a real calendar date in
  // exact YYYY-MM-DD form is ever accepted; everything else is null.
  function validIssueDate(raw) {
    var m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(typeof raw === "string" ? raw : "");
    if (!m) return null;
    var d = new Date(Date.UTC(+m[1], +m[2] - 1, +m[3]));
    return d.getUTCFullYear() === +m[1] && d.getUTCMonth() === +m[2] - 1 && d.getUTCDate() === +m[3] ? raw : null;
  }

  // Item ids start with the date of their issue: "2026-12-21-02-some-slug".
  function issueDateOfItem(id) {
    var s = String(id == null ? "" : id);
    return s.charAt(10) === "-" ? validIssueDate(s.slice(0, 10)) : null;
  }

  // Which issue does this address ask for? An explicit ?issue= wins; old e-mail and feed links
  // carry only ?item=, whose id names the issue. { date: null } means the latest one.
  function requestedIssue(params) {
    var raw = params.get("issue");
    if (raw) {
      var date = validIssueDate(raw);
      return { date: date, invalid: !date };
    }
    return { date: issueDateOfItem(params.get("item")), invalid: false };
  }

  // Weak lead: changelog / release / security-update / version-number headlines and Show HN posts.
  // Mirrored by `is_weak_lead` in crates/engine/src/emit.rs.
  var WEAK_LEAD_RE = /(changelog|\breleases?\b|\breleased\b|release notes|security updates? for|^\s*show hn\b|\bv\d+(\.\d+)+\b|\b\d+\.\d+\.\d+\b)/i;
  function isWeakLead(it) {
    return WEAK_LEAD_RE.test(it.headline || "") || WEAK_LEAD_RE.test(it.original_title || "") ||
           /^show hn/i.test(it.source_name || "");
  }

  // Mechanical prefixes produced by older engine runs; stripped for display.
  var BOILERPLATE = [
    /^[\s\S]{0,260}?tarafından yayımlanan [^:]{0,90}:\s*/,
    /^[\s\S]{0,220}?kaynağında sunulan [^:]{0,80}:\s*/,
    /^[\s\S]{0,220}?darboğazlarını inceler:\s*/
  ];
  // Whole summaries that say nothing about the item (issues before 2026-11-29).
  var EMPTY_SUMMARY = /Bağlantılı kaynakta birincil tartışma ve teknik özellikler mevcuttur\.?$|discussion and technical specification available at the linked source\.?$/i;

  function stripBoilerplate(text) {
    var s = String(text == null ? "" : text).trim();
    if (EMPTY_SUMMARY.test(s)) return "";
    for (var i = 0; i < BOILERPLATE.length; i++) {
      if (BOILERPLATE[i].test(s)) return s.replace(BOILERPLATE[i], "").trim();
    }
    return s;
  }

  // Only records marked "llm" were read by a language model. Issues before 2026-11-29 have no
  // summary_quality at all, and every one of their scores is the engine's fixed placeholder.
  function isExtractive(item) {
    return item.summary_quality !== "llm";
  }

  // Scores worth showing: extractive records carry invented constants in older JSON files.
  function shownScores(item) {
    var m = item.metrics || {};
    var num = function (v) { return typeof v === "number" && isFinite(v) ? v : null; };
    if (isExtractive(item)) return { final: null, novelty: null, rigor: null };
    return { final: num(m.final_score), novelty: num(m.llm_novelty), rigor: num(m.llm_rigor) };
  }

  // Language of a record's text when it differs from the edition: the Turkish edition falls back
  // to the English original when there is no translation.
  function foreignLang(item, lang) {
    return lang === "tr" && item.content_lang === "en" ? "en" : "";
  }

  // { llm, tr } counts for the issue's quality line; null for anything the engine did not report.
  function qualityCounts(stats, total) {
    var ok = function (v) { return Number.isInteger(v) && v >= 0 && v <= total ? v : null; };
    var s = stats || {};
    return { llm: ok(s.llm_count), tr: ok(s.tr_count) };
  }

  var MATH_SYM = {
    times: "×", cdot: "·", le: "≤", leq: "≤", leqslant: "≤", ge: "≥", geq: "≥", geqslant: "≥", neq: "≠", ne: "≠",
    approx: "≈", sim: "∼", simeq: "≃", cong: "≅", equiv: "≡", propto: "∝", ll: "≪", gg: "≫", lesssim: "≲", gtrsim: "≳",
    to: "→", rightarrow: "→", longrightarrow: "→", downarrow: "↓", leftarrow: "←", mapsto: "↦", Rightarrow: "⇒", leftrightarrow: "↔", infty: "∞", pm: "±", mp: "∓",
    "in": "∈", notin: "∉", subset: "⊂", subseteq: "⊆", supset: "⊃", supseteq: "⊇", cup: "∪", cap: "∩", setminus: "∖", emptyset: "∅",
    forall: "∀", exists: "∃", nabla: "∇", partial: "∂", sum: "∑", prod: "∏", "int": "∫", circ: "∘", ast: "∗", star: "⋆",
    otimes: "⊗", oplus: "⊕", wedge: "∧", vee: "∨", parallel: "∥", perp: "⊥", mid: "∣", sharp: "♯", dagger: "†", prime: "′",
    langle: "⟨", rangle: "⟩", lfloor: "⌊", rfloor: "⌋", lceil: "⌈", rceil: "⌉", dots: "…", ldots: "…", cdots: "⋯", vdots: "⋮",
    colon: ":", odot: "⊙", lVert: "‖", rVert: "‖", Vert: "‖", lvert: "|", rvert: "|", vert: "|",
    alpha: "α", beta: "β", gamma: "γ", delta: "δ", epsilon: "ε", varepsilon: "ε", zeta: "ζ", eta: "η", theta: "θ", iota: "ι",
    kappa: "κ", lambda: "λ", mu: "μ", nu: "ν", xi: "ξ", pi: "π", rho: "ρ", sigma: "σ", tau: "τ", upsilon: "υ", phi: "φ",
    varphi: "φ", chi: "χ", psi: "ψ", omega: "ω", Gamma: "Γ", Delta: "Δ", Theta: "Θ", Lambda: "Λ", Xi: "Ξ", Pi: "Π",
    Sigma: "Σ", Phi: "Φ", Psi: "Ψ", Omega: "Ω", ell: "ℓ", hbar: "ℏ", Re: "ℜ", Im: "ℑ", aleph: "ℵ"
  };
  var MATH_ACCENT = { tilde: "~", widetilde: "~", bar: "¯", overline: "¯", hat: "^", widehat: "^", dot: "˙", ddot: "¨", vec: "→" };
  // Limits as in math.rs: beyond them it is broken or hostile input, not a formula.
  var MATH_MAX_DEPTH = 24;
  var MATH_MAX_LEN = 1000;
  var MATH_DELIMITERS = [["\\(", "\\)", false], ["\\[", "\\]", true], ["$$", "$$", true], ["$", "$", false]];
  var MATH_BB = { C: "ℂ", H: "ℍ", N: "ℕ", P: "ℙ", Q: "ℚ", R: "ℝ", Z: "ℤ" };
  var MATH_CAL = { B: "ℬ", E: "ℰ", F: "ℱ", H: "ℋ", I: "ℐ", L: "ℒ", M: "ℳ", R: "ℛ" };

  // The subscription service is a separate Worker. Only an https: address (or this very origin,
  // for local testing) counts as configured.
  function apiBaseFrom(raw, origin) {
    try {
      var u = new URL(String(raw || "").trim());
      if (u.protocol === "https:" || u.origin === origin) return (u.origin + u.pathname).replace(/\/+$/, "");
    } catch (_) {}
    return "";
  }

  var EMAIL_RE = /^[^\s@<>()"',;:\\]+@[^\s@<>()"',;:\\]+\.[^\s@<>()"',;:\\]{2,}$/;
  function isEmail(raw) {
    return EMAIL_RE.test(raw) && !/[\u0000-\u001f\u007f]/.test(raw);
  }

  // What the page may claim about an unsubscribe attempt, before any request is made.
  function unsubState(apiBase, email, token) {
    if (!apiBase) return "off";
    return isEmail(email) && /^[0-9a-f]{32}$/i.test(token) ? "ask" : "invalid";
  }

  // Node (tests/ui.test.mjs) loads this file for the helpers above and stops here.
  if (typeof module === "object" && module.exports) {
    module.exports = {
      T: T,
      validIssueDate: validIssueDate,
      issueDateOfItem: issueDateOfItem,
      requestedIssue: requestedIssue,
      stripBoilerplate: stripBoilerplate,
      latexToMathml: latexToMathml,
      formatMathHtml: formatMathHtml,
      isExtractive: isExtractive,
      shownScores: shownScores,
      foreignLang: foreignLang,
      qualityCounts: qualityCounts,
      apiBaseFrom: apiBaseFrom,
      isEmail: isEmail,
      unsubState: unsubState,
      parseSearchQuery: parseSearchQuery,
      computeItemSearchScore: function (item, query, lang) {
        state = { lang: lang || "tr" };
        return computeItemSearchScore(item, parseSearchQuery(query));
      }
    };
    return;
  }

  // Runtime configuration from <script src="app.js" data-…> (no inline script under CSP).
  var CONFIG = (function (s) {
    function g(k) { return (s && s.getAttribute("data-" + k)) || ""; }
    return { apiUrl: apiBaseFrom(g("api-url"), window.location.origin), gformUrl: g("gform-url"), gformEmail: g("gform-email"), gformLang: g("gform-lang") };
  })(document.currentScript);

  var SUB_ENABLED = !!(CONFIG.apiUrl || CONFIG.gformUrl);

  var STORAGE_KEYS = {
    theme: "ahbar.theme.v2",
    lang: "ahbar.lang.v2",
    saved: "ahbar.saved.v2",
    seen: "ahbar.seen.v2",
    prefs: "ahbar.prefs.v2"
  };

  var bootLang = (window.__boot && window.__boot.lang) || loadStr(STORAGE_KEYS.lang, "tr");

  var state = {
    lang: bootLang,
    issue: null,
    issueCache: {},
    archive: [],
    canonicalTags: [],
    area: null,
    tag: null,
    query: "",
    sort: "score",
    savedOnly: false,
    sharedShelfIds: [],
    showAllList: false,
    cmpIds: [],
    comparing: false,
    filters: {
      code: false,
      papers: false,
      discussed: false
    },
    activeItemId: null,
    foreign: {}, // items of other issues, loaded for shared shelves and comparisons
    notice: null, // { kind, date } when an address points at an issue or item we do not have
    kbIndex: -1,
    visibleItems: [],
    // The browser keeps whole copies of saved records; withdrawn ones are dropped from it too.
    savedMap: withoutWithdrawn(loadJson(STORAGE_KEYS.saved, {})),
    seenMap: loadJson(STORAGE_KEYS.seen, {}),
    subToken: "",
    subPrefs: loadJson(STORAGE_KEYS.prefs, {
      email: "",
      mode: "standard",
      density: "three-per-area",
      frequency: "daily",
      content_filter: "all",
      lang: "tr",
      areas: AREAS.map(function (a) { return a.slug; }),
      tags: []
    })
  };

  function loadStr(key, fallback) {
    try {
      return localStorage.getItem(key) || fallback;
    } catch (_) {
      return fallback;
    }
  }

  function saveStr(key, val) {
    try {
      localStorage.setItem(key, val);
    } catch (_) {}
  }

  function loadJson(key, fallback) {
    try {
      var raw = localStorage.getItem(key);
      return raw ? JSON.parse(raw) : fallback;
    } catch (_) {
      return fallback;
    }
  }

  function withoutWithdrawn(saved) {
    Object.keys(saved || {}).forEach(function (id) {
      if (/^2026-10-(19|20)-/.test(id)) delete saved[id];
    });
    return saved;
  }

  function saveJson(key, val) {
    try {
      localStorage.setItem(key, JSON.stringify(val));
    } catch (_) {}
  }

  function esc(str) {
    return String(str == null ? "" : str)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function safeUrl(raw) {
    var s = String(raw == null ? "" : raw).trim();
    if (!s) return "#";
    try {
      var parsed = new URL(s, window.location.origin);
      if (parsed.protocol === "https:" || parsed.protocol === "http:") {
        return parsed.href;
      }
    } catch (_) {}
    return "#";
  }

  function isLikelyLatexMath(expr) {
    if (!expr || expr.length > 160) return false;
    if (/^\s|\s$/.test(expr)) return false;
    if (expr.indexOf(". ") !== -1 || expr.indexOf(".\n") !== -1) return false;
    if (/^[0-9]/.test(expr) && expr.indexOf("\\") === -1) {
      if (/^[0-9.,]+\s+[A-Za-z\u00C0-\u024F]{2,}/.test(expr)) return false;
      if (!/[\^_=<>+\-*\/]/.test(expr) && expr.length > 6) return false;
    }
    return true;
  }

  // Small LaTeX subset to native MathML. Text placed directly inside <mrow> is never painted, so
  // every character has to end up in a token element (mi, mn, mo, mtext).
  function mathLetters(text, base, special) {
    return text.replace(/[A-Z]/g, function (c) {
      return special[c] || String.fromCodePoint(base + c.charCodeAt(0) - 65);
    });
  }

  function latexToMathml(src) {
    var depth = 0;
    var toks = String(src).match(/\\[a-zA-Z]+|\\[\s\S]|\d+(?:\.\d+)?|\s+|[\uD800-\uDBFF][\uDC00-\uDFFF]|[\s\S]/g) || [];
    var i = 0;
    var tag = function (name, body) { return "<" + name + ">" + body + "</" + name + ">"; };

    // Raw text of a {...} argument, for \text{...} and letter styles.
    function rawArg() {
      while (/^\s+$/.test(toks[i] || "")) i += 1;
      if (toks[i] !== "{") return i < toks.length ? toks[i++] : "";
      var depth = 1;
      var out = "";
      i += 1;
      while (i < toks.length) {
        var k = toks[i++];
        if (k === "{") depth += 1;
        else if (k === "}" && --depth === 0) break;
        else if (k !== "}") out += k.length > 1 && k.charAt(0) === "\\" ? (hasOwn(MATH_SYM, k.slice(1)) ? MATH_SYM[k.slice(1)] : k.slice(1)) : k;
      }
      return out;
    }

    function row(untilBrace) {
      var out = "";
      while (i < toks.length) {
        if (toks[i] === "}") {
          i += 1;
          if (untilBrace) break;
          continue;
        }
        out += scripted();
      }
      return tag("mrow", out);
    }

    function arg() {
      while (/^\s+$/.test(toks[i] || "")) i += 1;
      return (i < toks.length && toks[i] !== "}" && atom()) || "<mrow></mrow>";
    }

    function scripted() {
      var base = toks[i] === "^" || toks[i] === "_" ? "<mrow></mrow>" : atom();
      var sup = "";
      var sub = "";
      while (toks[i] === "^" || toks[i] === "_") {
        if (toks[i++] === "^") sup += arg();
        else sub += arg();
      }
      if (sup || sub) base = base || "<mrow></mrow>"; // a script needs something to sit on
      if (sup && sub) return tag("msubsup", base + tag("mrow", sub) + tag("mrow", sup));
      if (sup) return tag("msup", base + tag("mrow", sup));
      if (sub) return tag("msub", base + tag("mrow", sub));
      return base;
    }

    function atom() {
      depth += 1;
      var out = atomInner();
      depth -= 1;
      return out;
    }

    function atomInner() {
      var k = toks[i++];
      if (depth > MATH_MAX_DEPTH && (k === "{" || k.charAt(0) === "\\")) return "";
      if (k === "{") return row(true);
      if (/^\s+$/.test(k)) return "";
      if (/^\d/.test(k)) return tag("mn", k);
      if (k.length > 1 && k.charAt(0) === "\\") {
        var name = k.slice(1);
        if (/^(left|right|bf|it|rm|cal|[bB]ig+[lrm]?|displaystyle|limits|,|;|!|:)$/.test(name)) return "";
        if (/^(quad|qquad|\s)$/.test(name)) return tag("mtext", "\u00a0");
        if (/^[dt]?frac$/.test(name)) return tag("mfrac", arg() + arg());
        if (name === "binom") return "<mrow><mo>(</mo><mfrac linethickness=\"0\">" + arg() + arg() + "</mfrac><mo>)</mo></mrow>";
        if (name === "sqrt") return tag("msqrt", arg());
        if (name === "mathbb") return tag("mi", esc(mathLetters(rawArg(), 0x1d538, MATH_BB)));
        if (name === "mathcal" || name === "mathscr") return tag("mi", esc(mathLetters(rawArg(), 0x1d49c, MATH_CAL)));
        if (name === "mathbf" || name === "boldsymbol" || name === "bm") return tag("mi", esc(mathLetters(rawArg(), 0x1d400, {})));
        if (/^(text|textit|textbf|textrm|textsf|texttt|textsc|textnormal|emph|mathrm|mathsf|mathtt|mathit|mathfrak|operatorname)$/.test(name)) return tag("mtext", esc(rawArg()));
        if (hasOwn(MATH_ACCENT, name)) return tag("mover", arg() + tag("mo", MATH_ACCENT[name]));
        if (hasOwn(MATH_SYM, name)) return tag(/^[α-ωΑ-Ωℓℏℜℑℵ∞∅]$/.test(MATH_SYM[name]) ? "mi" : "mo", MATH_SYM[name]);
        if (!/^[a-zA-Z]/.test(name)) return tag("mo", esc(name)); // \%, \{ and other escapes
        // \log, \max and anything unknown: upright word with thin spaces around it
        return tag("mtext", (i > 1 && !/^[(\[{|^_]$/.test(toks[i - 2]) ? "\u2009" : "") + name + (/^[(^_]$/.test(toks[i] || "") ? "" : "\u2009"));
      }
      return tag(/[a-zA-Z\u00C0-\u024F\u0370-\u03FF]/.test(k) || k.length > 1 ? "mi" : "mo", esc(k === "-" ? "−" : k));
    }

    return row(false);
  }

  function hasOwn(obj, key) {
    return Object.prototype.hasOwnProperty.call(obj, key);
  }

  function renderMathExpr(expr, isDisplay) {
    return '<math display="' + (isDisplay ? "block" : "inline") + '" class="m' + (isDisplay ? " m-block" : "") + '">' +
      latexToMathml(expr) + "</math>";
  }

  // Position of the closing delimiter, skipping "\\x" pairs that are not the delimiter itself.
  function findUnescaped(s, close, from) {
    for (var i = from; i < s.length; i += s.charAt(i) === "\\" ? 2 : 1) {
      if (s.startsWith(close, i)) return i;
    }
    return -1;
  }

  // Same rules as split_math in crates/shared/src/math.rs: amounts of money, "\\$" and delimiters
  // without a partner stay text.
  function formatMathHtml(input) {
    var s = String(input == null ? "" : input);
    var out = "";
    var i = 0;
    while (i < s.length) {
      if (s.startsWith("\\$", i)) {
        out += "$";
        i += 2;
        continue;
      }
      var d = MATH_DELIMITERS.find(function (pair) { return s.startsWith(pair[0], i); });
      var end = d ? findUnescaped(s, d[1], i + d[0].length) : -1;
      if (end !== -1) {
        var expr = s.slice(i + d[0].length, end);
        var after = end + d[1].length;
        // "$5M-$10M": the second sign starts another amount.
        var amount = /^[0-9]/.test(expr) && /^[0-9]/.test(s.slice(after, after + 1));
        if (expr.trim() && expr.length <= MATH_MAX_LEN && (d[0] !== "$" || (isLikelyLatexMath(expr) && !amount))) {
          out += renderMathExpr(expr, d[2]);
          i = after;
          continue;
        }
      }
      out += esc(s.charAt(i));
      i += 1;
    }
    return out;
  }

  function tr() {
    return T[state.lang] || T.tr;
  }

  function getArea(slug) {
    return AREAS.find(function (a) { return a.slug === slug; }) || AREAS[0];
  }

  function areaTitle(areaObj) {
    return state.lang === "tr" ? areaObj.tr : areaObj.en;
  }

  function areaDesc(areaObj) {
    return state.lang === "tr" ? areaObj.desc_tr : areaObj.desc_en;
  }

  function itemHeadline(item) {
    if (state.lang === "tr" && item.headline_tr) return item.headline_tr;
    return item.headline;
  }

  function itemSummary(item) {
    if (state.lang === "tr" && item.summary_tr) return item.summary_tr;
    return item.summary;
  }

  function itemSummarySimple(item) {
    if (state.lang === "tr") {
      if (item.summary_simple_tr) return item.summary_simple_tr;
      if (item.summary_tr) return item.summary_tr;
    }
    if (item.summary_simple) return item.summary_simple;
    return item.summary || "";
  }

  function itemSummaryTechnical(item) {
    if (state.lang === "tr") {
      if (item.summary_technical_tr) return item.summary_technical_tr;
      if (item.detail && item.detail.method_architecture_tr) return item.detail.method_architecture_tr;
    }
    if (item.summary_technical) return item.summary_technical;
    if (item.detail && item.detail.method_architecture) return item.detail.method_architecture;
    return "";
  }

  function itemDetailField(item, fieldName) {
    if (!item.detail) return "";
    if (state.lang === "tr" && item.detail[fieldName + "_tr"]) {
      return item.detail[fieldName + "_tr"];
    }
    return item.detail[fieldName] || "";
  }

  function extractHost(url) {
    try {
      return new URL(url).hostname.replace(/^www\./, "");
    } catch (_) {
      return "";
    }
  }

  // --- Theme (system default; explicit choice persisted) ---
  function effectiveTheme() {
    var cur = document.documentElement.getAttribute("data-theme");
    if (cur === "dark" || cur === "light") return cur;
    return window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  }

  function syncThemeButton() {
    var btn = document.getElementById("theme");
    var dark = effectiveTheme() === "dark";
    if (btn) {
      var t = tr();
      btn.setAttribute("aria-pressed", dark ? "true" : "false");
      btn.setAttribute("aria-label", dark ? t.themeToLight : t.themeToDark);
      btn.title = dark ? t.themeToLight : t.themeToDark;
    }
    var metas = document.querySelectorAll('meta[name="theme-color"]');
    var explicit = document.documentElement.getAttribute("data-theme");
    for (var i = 0; i < metas.length; i++) {
      if (explicit) {
        metas[i].setAttribute("content", explicit === "dark" ? "#12110e" : "#f8f6f0");
      } else {
        metas[i].setAttribute("content", /dark/.test(metas[i].getAttribute("media") || "") ? "#12110e" : "#f8f6f0");
      }
    }
  }

  function initTheme() {
    var saved = loadStr(STORAGE_KEYS.theme, "");
    if (saved === "dark" || saved === "light") {
      document.documentElement.setAttribute("data-theme", saved);
    }
    var btn = document.getElementById("theme");
    if (btn) {
      btn.onclick = function () {
        var next = effectiveTheme() === "dark" ? "light" : "dark";
        document.documentElement.setAttribute("data-theme", next);
        saveStr(STORAGE_KEYS.theme, next);
        syncThemeButton();
      };
    }
    if (window.matchMedia) {
      var mq = window.matchMedia("(prefers-color-scheme: dark)");
      if (mq.addEventListener) mq.addEventListener("change", syncThemeButton);
    }
    syncThemeButton();
  }

  // --- URL State ---
  function readUrlParams() {
    var p = new URLSearchParams(window.location.search);
    var langParam = p.get("lang");
    if (langParam === "tr" || langParam === "en") {
      state.lang = langParam;
      saveStr(STORAGE_KEYS.lang, langParam);
    }
    state.activeItemId = p.get("item") || null;
    var areaParam = p.get("area") || p.get("f");
    state.area = areaParam && AREAS.some(function (a) { return a.slug === areaParam; }) ? areaParam : null;
    state.tag = p.get("tag") || null;
    state.query = p.get("q") || "";
    state.showAllList = p.get("all") === "1";

    var sParam = p.get("s");
    if (sParam) {
      state.sharedShelfIds = sParam.split(",").map(function (x) { return x.trim(); }).filter(Boolean);
      state.savedOnly = true;
    } else {
      state.sharedShelfIds = [];
      state.savedOnly = p.get("saved") === "1";
    }

    var cmpParam = p.get("cmp");
    if (cmpParam) {
      state.cmpIds = cmpParam.split(",").map(function (x) { return x.trim(); }).filter(Boolean).slice(0, 3);
      state.comparing = state.cmpIds.length > 0;
    } else {
      state.comparing = false;
    }

    var qInput = document.getElementById("q");
    if (qInput) qInput.value = state.query;

    // Signed links from the e-mails. The token stays in memory: never stored, never left in the
    // address bar (pushUrl rewrites it).
    var email = p.get("email") || "";
    state.subToken = p.get("token") || state.subToken;
    var want = requestedIssue(p);
    if (p.get("prefs") === "1") {
      if (email) state.subPrefs.email = email;
      pushUrl(true);
      setTimeout(openSubDialog, 120);
    } else if (p.get("unsub") === "1") {
      var token = p.get("token") || "";
      pushUrl(true);
      setTimeout(function () { openUnsubDialog(email, token); }, 120);
    }
    return want;
  }

  var lastSearch = window.location.search;

  function pushUrl(replace) {
    var p = new URLSearchParams();
    if (state.lang === "en") p.set("lang", "en");
    // A saved item can come from another issue than the one on screen; its id knows better.
    var issueDate = (!state.comparing && issueDateOfItem(state.activeItemId)) || (state.issue && state.issue.date);
    if (issueDate && latestDate() && issueDate !== latestDate()) p.set("issue", issueDate);
    if (state.comparing && state.cmpIds.length > 0) {
      p.set("cmp", state.cmpIds.join(","));
    } else if (state.activeItemId) {
      p.set("item", state.activeItemId);
    } else if (state.sharedShelfIds.length > 0) {
      p.set("s", state.sharedShelfIds.join(","));
    } else {
      if (state.showAllList) p.set("all", "1");
      if (state.area) p.set("area", state.area);
      if (state.tag) p.set("tag", state.tag);
      if (state.query) p.set("q", state.query);
      if (state.savedOnly) p.set("saved", "1");
    }
    var qs = p.toString();
    var url = qs ? "?" + qs : window.location.pathname;
    if (replace) window.history.replaceState(null, "", url);
    else window.history.pushState(null, "", url);
    lastSearch = window.location.search;
  }

  function isAtHome() {
    return (
      !state.activeItemId &&
      !state.comparing &&
      !state.showAllList &&
      !state.area &&
      !state.tag &&
      !state.query.trim() &&
      !state.savedOnly &&
      !state.filters.code &&
      !state.filters.papers &&
      !state.filters.discussed
    );
  }

  // --- Data Loading (split language payloads; lite first, full on demand) ---
  // boot.js pre-fetches data/latest.<lang>.lite.json (no Layer-2 `detail`, no clustered
  // sources). The full payload is fetched lazily the first time it is needed: detail page,
  // compare table, exports, or the first search keystroke (search also scores `detail`).
  function fetchJson(path) {
    return fetch(path, { cache: "no-cache" }).then(function (r) {
      if (!r.ok) throw new Error("HTTP " + r.status);
      return r.json();
    });
  }

  function issuePaths(lang, issueDate, lite) {
    var base = issueDate ? "data/issues/" + issueDate : "data/latest";
    return {
      lite: base + "." + lang + ".lite.json",
      full: base + "." + lang + ".json",
      legacy: base + ".json"
    };
  }

  function markLite(iss, isLite) {
    if (iss) iss.__lite = !!isLite;
    return iss;
  }

  // Issues before this date were published without the *.lite.json payloads.
  var FIRST_LITE_ISSUE = "2026-11-29";

  function fetchIssueForLang(lang, issueDate, wantFull) {
    var key = (issueDate || "latest") + ":" + lang;
    var cached = state.issueCache[key];
    if (cached && (!wantFull || !cached.__lite)) return Promise.resolve(cached);
    var p = issuePaths(lang, issueDate);
    var chain = wantFull || (issueDate && issueDate < FIRST_LITE_ISSUE)
      ? fetchJson(p.full).then(function (j) { return markLite(j, false); })
      : fetchJson(p.lite).then(function (j) { return markLite(j, true); })
          .catch(function () { return fetchJson(p.full).then(function (j) { return markLite(j, false); }); });
    return chain
      .catch(function () {
        return fetchJson(p.legacy).then(function (j) { return markLite(j, false); });
      })
      .then(function (iss) {
        if (iss) state.issueCache[key] = iss;
        return iss;
      });
  }

  function latestDate() {
    return state.archive.length ? state.archive[0].date : null;
  }

  // Date of the issue on screen, or null when it is the latest one.
  function currentIssueDate() {
    return state.issue && latestDate() && state.issue.date !== latestDate() ? state.issue.date : null;
  }

  function homeHref() {
    var date = currentIssueDate();
    return date ? "?issue=" + date : "./";
  }

  // In-page addresses keep the issue being read, so "open in new tab" does not jump to today.
  function hrefFor(key, value) {
    var date = currentIssueDate();
    return "?" + (date ? "issue=" + date + "&" : "") + key + "=" + encodeURIComponent(value);
  }

  var fullPending = null;
  // Resolves once state.issue carries Layer-2 detail. Re-renders when it upgrades.
  function ensureFull(rerender) {
    if (!state.issue || !state.issue.__lite) return Promise.resolve(state.issue);
    if (fullPending) return fullPending;
    var lang = state.lang;
    var date = currentIssueDate();
    fullPending = fetchIssueForLang(lang, date, true)
      .then(function (full) {
        fullPending = null;
        if (full && state.lang === lang && state.issue && state.issue.date === full.date) {
          state.issue = full;
          if (rerender !== false) renderAll();
        }
        return state.issue;
      })
      .catch(function () {
        fullPending = null;
        return state.issue;
      });
    return fullPending;
  }

  function itemById(id) {
    return ((state.issue && state.issue.items) || []).find(function (i) { return i.id === id; }) ||
           state.foreign[id] || state.savedMap[id];
  }

  // Items of other issues (comparison, shelf, saved) come from lite files or the browser's storage.
  // Loads the full issue of each one without Layer-2 detail, once, and draws again unless `quiet`.
  // Returns what is still on its way.
  var fullForeign = {};
  function ensureForeignDetail(items, quiet) {
    var lang = state.lang;
    var pending = [];
    items.forEach(function (item) {
      var date = item.detail ? null : issueDateOfItem(item.id);
      if (!date || date === state.issue.date || !state.archive.some(function (e) { return e.date === date; })) return;
      var key = date + ":" + lang;
      var load = fullForeign[key];
      if (!load) {
        load = fullForeign[key] = { done: false, draw: false };
        load.promise = fetchIssueForLang(lang, date === latestDate() ? null : date, true)
          .then(function (full) {
            if (state.lang === lang) full.items.forEach(function (i) { state.foreign[i.id] = i; });
          })
          .catch(function () {})
          .then(function () {
            load.done = true;
            if (load.draw && state.lang === lang) renderAll();
          });
      }
      if (!load.done) {
        load.draw = load.draw || !quiet;
        pending.push(load.promise);
      }
    });
    return pending;
  }

  // A shared shelf (?s=) or comparison (?cmp=) can mix issues; fetch the ones its ids name.
  function loadForeignItems(iss) {
    var dates = {};
    state.sharedShelfIds.concat(state.cmpIds).forEach(function (id) {
      var d = issueDateOfItem(id);
      if (d && d !== iss.date && state.archive.some(function (e) { return e.date === d; })) dates[d] = true;
    });
    return Promise.allSettled(Object.keys(dates).slice(0, 10).map(function (d) {
      return fetchIssueForLang(state.lang, d === latestDate() ? null : d, false).then(function (other) {
        other.items.forEach(function (i) { state.foreign[i.id] = i; });
      });
    })).then(function () { return iss; });
  }

  var indexReady = null;
  function loadIndex() {
    if (!indexReady) {
      indexReady = Promise.allSettled([fetchJson("data/archive.json"), fetchJson("data/tags.json")]).then(function (res) {
        if (res[0].status === "fulfilled" && Array.isArray(res[0].value)) {
          state.archive = res[0].value.filter(function (e) { return e && validIssueDate(e.date); });
        }
        if (res[1].status === "fulfilled" && Array.isArray(res[1].value)) state.canonicalTags = res[1].value;
      });
    }
    return indexReady;
  }

  function loadLatest() {
    var B = window.__boot;
    var boot = B && B.lang === state.lang && B.issuePromise;
    if (!boot || state.issueCache["latest:" + state.lang]) return fetchIssueForLang(state.lang, null, false);
    return boot.then(function (iss) {
      if (!iss) return fetchIssueForLang(state.lang, null, false);
      markLite(iss, B.lite !== false && !!iss.lite);
      state.issueCache["latest:" + state.lang] = iss;
      return iss;
    });
  }

  // Resolves the address bar to an issue. A date we never published, or one that fails to load,
  // becomes a visible notice over the latest issue instead of a silent jump to the front page.
  var routeSeq = 0;
  function openRoute() {
    var seq = ++routeSeq;
    var want = readUrlParams();
    var notice = want.invalid ? { kind: "issue-invalid" } : null;
    return loadIndex()
      .then(function () {
        if (notice || !want.date || want.date === latestDate()) return loadLatest();
        if (state.archive.length && !state.archive.some(function (e) { return e.date === want.date; })) {
          notice = { kind: "issue-missing", date: want.date };
          return loadLatest();
        }
        return fetchIssueForLang(state.lang, want.date, false).catch(function () {
          notice = { kind: "issue-failed", date: want.date };
          return loadLatest();
        });
      })
      .then(loadForeignItems)
      .catch(function () { return null; })
      .then(function (iss) {
        if (seq !== routeSeq) return;
        document.documentElement.classList.remove("pending");
        if (iss) state.issue = iss;
        if (!state.issue) {
          renderLoadError();
          return;
        }
        state.notice = notice;
        renderAll();
      });
  }

  function renderLoadError() {
    var mainEl = document.getElementById("list");
    if (!mainEl || mainEl.querySelector("[data-pre]")) return;
    var trk = state.lang === "tr";
    mainEl.innerHTML =
      '<div class="none"><h2>' + (trk ? "Sayı yüklenemedi" : "Issue could not be loaded") + "</h2><p>" +
      (trk ? "Bağlantını kontrol edip sayfayı yenile. Düz metin baskısı her zaman açıktır." : "Check your connection and reload. The plain-text edition is always available.") +
      '</p><p><a class="btn" href="' + esc(tr().staticHref) + '">' + esc(tr().staticLbl) + "</a></p></div>";
  }

  function loadIssueDate(dateStr) {
    var seq = ++routeSeq;
    var wanted = dateStr === latestDate() ? null : validIssueDate(dateStr);
    fetchIssueForLang(state.lang, wanted, false)
      .then(function (iss) {
        if (seq !== routeSeq) return;
        state.issue = iss;
        state.activeItemId = null;
        state.notice = null;
        pushUrl(false);
        renderAll();
      })
      .catch(function () {
        if (seq !== routeSeq) return;
        state.notice = { kind: "issue-failed", date: wanted };
        renderAll();
      });
  }

  function switchLanguage(nextLang) {
    var seq = ++routeSeq;
    var date = currentIssueDate();
    var prev = state.lang;
    state.lang = nextLang;
    fetchIssueForLang(nextLang, date, false)
      .then(loadForeignItems)
      .then(function (iss) {
        if (seq !== routeSeq) return;
        saveStr(STORAGE_KEYS.lang, nextLang);
        state.issue = iss;
        if (!state.notice) pushUrl(true);
        renderAll();
      })
      .catch(function () {
        if (seq !== routeSeq) return;
        state.lang = prev;
        announce(tr().langFail);
      });
  }

  // --- Filtering ---

  // --- Hybrid / Fuzzy / Field-Weighted Search Engine ---
  function foldDiacritics(str) {
    if (!str) return "";
    return str
      .toLowerCase()
      .replace(/\u0307/g, "")
      .replace(/[çÇ]/g, "c")
      .replace(/[ğĞ]/g, "g")
      .replace(/[ıİI]/g, "i")
      .replace(/[öÖ]/g, "o")
      .replace(/[şŞ]/g, "s")
      .replace(/[üÜ]/g, "u")
      .replace(/[âÂ]/g, "a")
      .replace(/[îÎ]/g, "i")
      .replace(/[ûÛ]/g, "u")
      .replace(/[éèêë]/g, "e");
  }

  function levenshteinDistance(a, b) {
    if (a === b) return 0;
    var al = a.length, bl = b.length;
    var row = [];
    for (var i = 0; i <= bl; i++) row[i] = i;
    for (var i = 1; i <= al; i++) {
      var prev = i;
      for (var j = 1; j <= bl; j++) {
        var val = (a.charAt(i - 1) === b.charAt(j - 1)) ? row[j - 1] : Math.min(row[j - 1], row[j], prev) + 1;
        row[j - 1] = prev;
        prev = val;
      }
      row[bl] = prev;
    }
    return row[bl];
  }

  function fuzzyMatchText(text, token) {
    var words = text.split(/[\s,.:;!?\"\'()\[\]{}<>\/\\_-]+/);
    for (var i = 0; i < words.length; i++) {
      var w = words[i];
      if (Math.abs(w.length - token.length) <= 1 && w.length >= 4) {
        if (levenshteinDistance(w, token) <= 1) return true;
      }
    }
    return false;
  }

  // Keys and values are folded too: a Turkish phone keyboard starts the query with "İs:paper".
  function parseSearchQuery(rawQuery) {
    var textTokens = [];
    var filters = {
      author: null,
      area: null,
      tag: null,
      minScore: null,
      isPaper: false,
      isCode: false,
      isTop: false
    };

    var parts = rawQuery.trim().split(/\s+/);
    for (var i = 0; i < parts.length; i++) {
      var part = parts[i];
      if (!part) continue;
      var colon = part.indexOf(":");
      if (colon !== -1) {
        var key = foldDiacritics(part.slice(0, colon));
        var val = foldDiacritics(part.slice(colon + 1));
        if (key === "author" || key === "yazar") {
          filters.author = val;
        } else if (key === "area" || key === "alan" || key === "kat") {
          filters.area = val;
        } else if (key === "tag" || key === "etiket") {
          filters.tag = val.replace(/^#/, "");
        } else if (key === "min" || key === "score" || key === "puan") {
          filters.minScore = parseFloat(val) || null;
        } else if (key === "is") {
          if (val === "paper" || val === "makale") filters.isPaper = true;
          if (val === "code" || val === "kod") filters.isCode = true;
          if (val === "top" || val === "seckin") filters.isTop = true;
        } else {
          textTokens.push(foldDiacritics(part));
        }
      } else if (part.charAt(0) === "#") {
        filters.tag = foldDiacritics(part.slice(1));
      } else {
        textTokens.push(foldDiacritics(part));
      }
    }
    return { tokens: textTokens, filters: filters };
  }

  function computeItemSearchScore(item, queryParsed) {
    var f = queryParsed.filters;
    if (f.area && item.area !== f.area) {
      // A field's own code means that field only: "cs" is also inside "Physics" and "Economics".
      if (AREAS.some(function (a) { return a.slug === f.area; })) return 0;
      var aMeta = getArea(item.area);
      if (foldDiacritics(aMeta.tr + " " + aMeta.en).indexOf(f.area) === -1) return 0;
    }
    if (f.tag) {
      var hasTag = (item.tags || []).some(function (t) {
        return foldDiacritics(t).indexOf(f.tag) !== -1;
      });
      if (!hasTag) return 0;
    }
    if (f.author) {
      var hasAuthor = (item.authors || []).some(function (au) {
        return foldDiacritics(au).indexOf(f.author) !== -1;
      });
      if (!hasAuthor) return 0;
    }
    if (f.minScore !== null) {
      if (!item.metrics || item.metrics.final_score < f.minScore) return 0;
    }
    if (f.isPaper && !item.is_paper) return 0;
    if (f.isCode && !(item.links && item.links.code_url)) return 0;
    if (f.isTop && !item.is_top_pick) return 0;

    var tokens = queryParsed.tokens;
    if (tokens.length === 0) return 1.0;

    var headFold = foldDiacritics(itemHeadline(item));
    var origFold = foldDiacritics(item.original_title || "");
    // The card prints summary_simple; what can be read there must be findable.
    var summaryFold = foldDiacritics([itemSummary(item), itemSummarySimple(item), itemSummaryTechnical(item)].join(" "));
    var sourceFold = foldDiacritics(item.source_name || "");
    var tagsFold = (item.tags || []).map(foldDiacritics).join(" ");
    var authorsFold = (item.authors || []).map(foldDiacritics).join(" ");
    var detailFold = foldDiacritics(
      (item.detail && [item.detail.problem_context, item.detail.method_architecture, item.detail.findings_tradeoffs].join(" ")) || ""
    );

    var totalScore = 0;
    for (var i = 0; i < tokens.length; i++) {
      var tok = tokens[i];
      var tokScore = 0;
      if (headFold.indexOf(tok) !== -1) tokScore += 12;
      if (origFold.indexOf(tok) !== -1) tokScore += 10;
      if (tagsFold.indexOf(tok) !== -1) tokScore += 7;
      if (authorsFold.indexOf(tok) !== -1) tokScore += 5;
      if (summaryFold.indexOf(tok) !== -1) tokScore += 3;
      if (sourceFold.indexOf(tok) !== -1) tokScore += 2;
      if (detailFold.indexOf(tok) !== -1) tokScore += 2;

      if (tokScore === 0 && tok.length >= 5) {
        if (fuzzyMatchText(headFold, tok)) tokScore += 6;
        else if (fuzzyMatchText(origFold, tok)) tokScore += 5;
        else if (fuzzyMatchText(tagsFold, tok)) tokScore += 4;
        else if (fuzzyMatchText(summaryFold, tok)) tokScore += 2;
      }

      if (tokScore === 0) {
        return 0;
      }
      totalScore += tokScore;
    }

    return totalScore;
  }

  function matchesItem(item, ignoreArea, ignoreTag) {
    if (state.savedOnly && !state.savedMap[item.id]) return false;
    if (!ignoreArea && state.area && item.area !== state.area) return false;
    if (!ignoreTag && state.tag && (item.tags || []).indexOf(state.tag) === -1) return false;
    if (state.filters.code && !(item.links && item.links.code_url)) return false;
    if (state.filters.papers && !item.is_paper) return false;
    if (state.filters.discussed && !((item.links && item.links.discussion_url) || (item.metrics && item.metrics.community_points > 0))) {
      return false;
    }
    if (state.query.trim()) {
      var qParsed = parseSearchQuery(state.query);
      var score = computeItemSearchScore(item, qParsed);
      if (score <= 0) return false;
      item._matchScore = score;
    }
    return true;
  }

  function getFilteredItems() {
    if (!state.issue || !state.issue.items) return [];
    if (state.sharedShelfIds.length > 0) {
      return state.sharedShelfIds
        .map(itemById)
        .filter(Boolean);
    }
    if (state.savedOnly) {
      return Object.keys(state.savedMap)
        .map(itemById)
        .filter(Boolean);
    }
    var list = state.issue.items.filter(function (i) { return matchesItem(i, false, false); });
    list.sort(function (a, b) {
      if (state.query.trim()) {
        var sa = a._matchScore || 0;
        var sb = b._matchScore || 0;
        if (sb !== sa) return sb - sa;
      }
      if (state.sort === "community") {
        var pa = (a.metrics && a.metrics.community_points) || 0;
        var pb = (b.metrics && b.metrics.community_points) || 0;
        if (pb !== pa) return pb - pa;
      } else if (state.sort === "source") {
        var cmp = (a.source_name || "").localeCompare(b.source_name || "");
        if (cmp !== 0) return cmp;
      }
      return ((b.metrics && b.metrics.final_score) || 0) - ((a.metrics && a.metrics.final_score) || 0);
    });
    return list;
  }

  // --- Presentation helpers -------------------------------------------------------
  function cardSummary(item) {
    return stripBoilerplate(itemSummarySimple(item));
  }

  // True when a card's dek would add nothing: empty, a few characters, or the headline again
  // (common for extractive summaries of title-only posts). Mirrors `dek_adds_nothing` in emit.rs.
  function dekAddsNothing(dek, headline) {
    var norm = function (x) { return String(x == null ? "" : x).replace(/[^\p{L}\p{N}]/gu, "").toLowerCase(); };
    var d = norm(dek);
    return Array.from(d).length < 12 || d === norm(headline);
  }

  function dekHtml(item, clamp) {
    var sum = cardSummary(item);
    if (dekAddsNothing(sum, cleanHeadline(item))) return "";
    return '<p class="dek ' + clamp + '"' + langAttr(item) + ">" + formatMathHtml(sum) + "</p>";
  }

  function techSummary(item) {
    if (isExtractive(item)) return ""; // the "mechanism" would be the source's second sentence
    var s = stripBoilerplate(itemSummaryTechnical(item));
    if (!s) return "";
    if (s === cardSummary(item)) return "";
    return s;
  }

  // "Title — Source (Area)" → "Title". Source and area are shown in the dateline instead.
  function cleanHeadline(item) {
    var h = String(itemHeadline(item) || "").trim();
    var src = String(item.source_name || "").trim();
    var seps = [" — ", " – ", " - ", " | "];
    if (src) {
      for (var i = 0; i < seps.length; i++) {
        var marker = seps[i] + src;
        var at = h.lastIndexOf(marker);
        if (at > 0) {
          var rest = h.slice(at + marker.length).trim();
          if (rest === "" || /^\([^()]*\)$/.test(rest)) {
            h = h.slice(0, at).trim();
            break;
          }
        }
      }
    }
    var m = h.match(/^(.*\S)\s+\(([^()]+)\)$/);
    if (m) {
      var inner = m[2].trim();
      var isArea = AREAS.some(function (a) { return a.tr === inner || a.en === inner; });
      if (isArea) h = m[1].trim();
    }
    return h || item.original_title || item.headline || "";
  }

  function fmt1(n) {
    var s = n.toFixed(1);
    return state.lang === "tr" ? s.replace(".", ",") : s;
  }

  function langAttr(item) {
    var l = foreignLang(item, state.lang);
    return l ? ' lang="' + l + '"' : "";
  }

  // Source names are proper names; without lang a Turkish page upper-cases and reads them wrongly.
  function textLang(text) {
    return /[ğĞşŞıİ]/.test(text || "") ? "tr" : "en";
  }

  function sourceHtml(name) {
    return '<span class="src" lang="' + textLang(name) + '">' + esc(name) + "</span>";
  }

  function qualityMarks(item) {
    var t = tr();
    return (isExtractive(item) ? '<span class="xq" title="' + esc(t.extractiveTip) + '">' + esc(t.extractive) + "</span>" : "") +
      (foreignLang(item, state.lang) ? '<span class="lang-en">' + esc(t.inEnglish) + "</span>" : "");
  }

  function qualityLine() {
    var t = tr();
    var total = (state.issue.items || []).length;
    var q = qualityCounts(state.issue.stats, total);
    var parts = [];
    if (q.llm !== null) parts.push(t.qualityLlm(q.llm, total));
    if (q.tr !== null && state.lang === "tr") parts.push(t.qualityTr(q.tr, total));
    return parts.length ? '<p class="quality"><span>' + parts.join("</span><span>") + "</span></p>" : "";
  }

  function pad2(n) {
    return String(n).padStart(2, "0");
  }

  function score(item) {
    return (item.metrics && item.metrics.final_score) || 0;
  }

  function waybackUrl(url) {
    var u = safeUrl(url);
    if (u === "#") return "#";
    return "https://web.archive.org/web/*/" + encodeURIComponent(u);
  }

  function longDate(iso, withWeekday) {
    var m = /^(\d{4})-(\d{2})-(\d{2})/.exec(iso || "");
    if (!m) return iso || "";
    var d = new Date(Date.UTC(+m[1], +m[2] - 1, +m[3]));
    var loc = state.lang === "tr" ? "tr-TR" : "en-GB";
    try {
      var day = new Intl.DateTimeFormat(loc, { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" }).format(d);
      if (!withWeekday) return day;
      var wd = new Intl.DateTimeFormat(loc, { weekday: "long", timeZone: "UTC" }).format(d);
      return { day: day, weekday: wd };
    } catch (_) {
      return withWeekday ? { day: iso, weekday: "" } : iso;
    }
  }

  function prefersReducedMotion() {
    return !!(window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches);
  }

  function scrollTopNow() {
    window.scrollTo({ top: 0, behavior: prefersReducedMotion() ? "auto" : "smooth" });
  }

  function announce(msg) {
    var live = document.getElementById("live");
    if (live) live.textContent = msg;
  }

  // Front-page selection: one pick per area (top pick, else first; weak leads only as a last
  // resort), then non-weak, LLM summaries and papers first, then by score.
  // Mirrored exactly by `front_page_picks` in crates/engine/src/emit.rs (prerender).
  // Lead + two seconds + four briefs. Mirrors FRONT_PAGE_SLOTS in emit.rs.
  var FRONT_PAGE_SLOTS = 7;

  function frontPagePicks(items) {
    var picks = [];
    AREAS.forEach(function (a) {
      var inArea = items.filter(function (i) { return i.area === a.slug; });
      var it = inArea.find(function (i) { return i.is_top_pick && !isWeakLead(i); }) ||
               inArea.find(function (i) { return !isWeakLead(i); }) ||
               inArea.find(function (i) { return i.is_top_pick; }) ||
               inArea[0];
      if (it) picks.push(it);
    });
    function rank(it) {
      return (isWeakLead(it) ? 4 : 0) + (isExtractive(it) ? 2 : 0) + (it.is_paper ? 0 : 1);
    }
    return picks
      .map(function (it, idx) { return { it: it, idx: idx }; })
      .sort(function (x, y) { return rank(x.it) - rank(y.it) || score(y.it) - score(x.it) || x.idx - y.idx; })
      .map(function (x) { return x.it; });
  }

  // --- Render Chrome (masthead, sidebar, tray, footer) ----------------------------
  function renderChrome() {
    var t = tr();
    document.documentElement.lang = state.lang;

    var atHome = isAtHome();
    document.body.classList.toggle("at-home", atHome);
    document.body.classList.toggle("calm", atHome);

    var iss = state.issue;
    var issueNo = iss ? iss.issue_number : 1;
    var dates = longDate(iss ? iss.date : "", true);

    var earL = document.getElementById("ear-l");
    if (earL) earL.innerHTML = "<b>" + esc(t.issueLbl(issueNo)) + "</b> · " + esc(t.edition(iss && iss.edition_type));
    var earR = document.getElementById("ear-r");
    if (earR) earR.innerHTML = "<b>" + esc(dates.day || "") + "</b>" + (dates.weekday ? " · " + esc(dates.weekday) : "");
    var heroEl = document.getElementById("hero");
    if (heroEl) heroEl.textContent = t.hero;
    var logo = document.getElementById("logo");
    if (logo) logo.setAttribute("aria-label", t.logoLbl);
    var actsNav = document.getElementById("acts");
    if (actsNav) actsNav.setAttribute("aria-label", t.actsLbl);
    var skip = document.getElementById("skip");
    if (skip) skip.textContent = t.skip;

    var qEl = document.getElementById("q");
    if (qEl) qEl.placeholder = t.ph;
    var qL = document.getElementById("q-l");
    if (qL) qL.textContent = t.searchLbl;

    var audioBtn = document.getElementById("audiobtn");
    if (audioBtn) {
      audioBtn.onclick = toggleAudioBrief;
      if (!audioState.speaking) audioBtn.textContent = t.audioBriefBtn;
    }
    var adToggle = document.getElementById("ad-toggle");
    if (adToggle) adToggle.onclick = toggleAudioBrief;
    var adPrev = document.getElementById("ad-prev");
    if (adPrev) adPrev.onclick = prevAudioItem;
    var adNext = document.getElementById("ad-next");
    if (adNext) adNext.onclick = nextAudioItem;
    var adRate = document.getElementById("ad-rate");
    if (adRate) adRate.onclick = cycleAudioRate;
    var adStop = document.getElementById("ad-stop");
    if (adStop) adStop.onclick = stopAudioBrief;

    var savedBtn = document.getElementById("savedb");
    var savedCount = Object.keys(state.savedMap).length;
    if (savedBtn) {
      savedBtn.setAttribute("aria-pressed", state.savedOnly ? "true" : "false");
      savedBtn.innerHTML = esc(t.saved) + (savedCount ? ' <span class="c">' + savedCount + "</span>" : "");
    }

    var emailPrev = document.getElementById("emailprev");
    if (emailPrev) {
      emailPrev.textContent = t.emailPrev;
      emailPrev.href = t.emailHref;
    }
    var subPrev = document.getElementById("sub-prev");
    if (subPrev) {
      subPrev.textContent = t.emailPrev;
      subPrev.href = t.emailHref;
    }
    var staticFoot = document.getElementById("static-foot");
    if (staticFoot) {
      staticFoot.textContent = t.staticLbl;
      staticFoot.href = t.staticHref;
    }
    var subBtn = document.getElementById("subbtn");
    if (subBtn) subBtn.textContent = SUB_ENABLED ? t.subscribe : t.follow;
    var randBtn = document.getElementById("rand");
    if (randBtn) randBtn.textContent = t.rand;
    var kbBtn = document.getElementById("kbbtn");
    if (kbBtn) {
      kbBtn.textContent = t.kbShort;
      kbBtn.title = t.kbTitle + " (?)";
    }
    var moreBtn = document.getElementById("morebtn");
    if (moreBtn) moreBtn.textContent = t.menu;
    var topT = document.getElementById("top-t");
    if (topT) topT.textContent = t.toTop;
    var langBtn = document.getElementById("langbtn");
    if (langBtn) {
      langBtn.textContent = t.langBtn;
      langBtn.title = t.langTitle;
      langBtn.setAttribute("lang", state.lang === "tr" ? "en" : "tr");
    }
    syncThemeButton();

    // Compare tray
    var trayEl = document.getElementById("tray");
    var trayGo = document.getElementById("tray-go");
    var trayClear = document.getElementById("tray-clear");
    if (trayEl && trayGo && trayClear) {
      if (state.cmpIds.length > 0 && !state.comparing) {
        trayEl.hidden = false;
        trayGo.textContent = t.cmpGo(state.cmpIds.length);
        trayGo.href = hrefFor("cmp", state.cmpIds.join(","));
        trayClear.textContent = t.cmpClear;
      } else {
        trayEl.hidden = true;
      }
    }

    // Sticky Fihrist sidebar (non-home views)
    var navEl = document.getElementById("nav");
    if (navEl && iss) {
      var allItems = iss.items || [];
      var activeAreaSlug = state.area;
      if (state.activeItemId) {
        var curItem = allItems.find(function (i) { return i.id === state.activeItemId; });
        if (curItem) activeAreaSlug = curItem.area;
      }
      var navHtml = '<h2 class="side-k">' + esc(t.sideHead) + "</h2><ol>";
      AREAS.forEach(function (a) {
        var cnt = allItems.filter(function (i) { return i.area === a.slug; }).length;
        var isOn = activeAreaSlug === a.slug;
        navHtml +=
          '<li><a href="' + hrefFor("area", a.slug) + '" class="' + (isOn ? "on" : "") + '" data-area="' + esc(a.slug) + '"' +
          (isOn ? ' aria-current="page"' : "") + ">" +
          '<span class="rn">' + esc(a.numeral) + "</span>" +
          '<span class="t">' + esc(areaTitle(a)) + "</span>" +
          '<span class="n">' + cnt + "</span>" +
          "</a></li>";
      });
      navHtml += "</ol>";
      navHtml += '<a href="' + homeHref() + '" class="all" data-home="1">' + esc(t.allAreas) + "</a>";
      navEl.innerHTML = navHtml;
    }

    var footT = document.getElementById("foot-t");
    if (footT && iss) {
      var sCount = iss.stats ? iss.stats.sources_checked : 0;
      footT.innerHTML = iss.correction ? "" : t.footText(longDate(iss.date, false), sCount);
    }
    var expLbl = document.getElementById("l-exp");
    if (expLbl) expLbl.textContent = t.expLbl;
    var footKb = document.getElementById("foot-kb");
    if (footKb) footKb.innerHTML = t.kbFoot;
    var colo = document.getElementById("colo");
    if (colo) colo.textContent = t.colophon;
  }

  // --- Toolbar (.tb) & record (.rec) builders --------------------------------------
  function buildToolbarHtml(shownCount, totalCount) {
    var t = tr();
    var activeFilterCount =
      (state.tag ? 1 : 0) +
      (state.filters.code ? 1 : 0) +
      (state.filters.papers ? 1 : 0) +
      (state.filters.discussed ? 1 : 0);

    var archiveOpts = (state.archive.length ? state.archive : [state.issue]).map(function (entry) {
      var sel = entry.date === state.issue.date ? " selected" : "";
      var lbl = t.issueLbl(entry.issue_number) + " · " + entry.date + (entry.edition_type === "weekend" ? " · " + t.weekendShort : "");
      return '<option value="' + esc(entry.date) + '"' + sel + ">" + esc(lbl) + "</option>";
    }).join("");

    var activeTagChip = state.tag
      ? '<button type="button" class="chip on" data-clear-tag="1" aria-label="' + esc(t.removeTag(state.tag)) + '">#' + esc(state.tag) + ' <span class="x" aria-hidden="true">✕</span></button>'
      : "";

    var rssHref = state.tag
      ? "feed/tag-" + encodeURIComponent(state.tag) + ".xml"
      : state.area
        ? "feed/area-" + encodeURIComponent(state.area) + ".xml"
        : "feed/all.xml";

    function toggle(key, label) {
      return '<button type="button" class="chip" data-toggle-filter="' + key + '" aria-pressed="' + (state.filters[key] ? "true" : "false") + '">' + esc(label) + "</button>";
    }

    return (
      '<div class="tb">' +
        '<button type="button" class="chip' + (activeFilterCount ? " on" : "") + '" id="open-filt-btn" aria-haspopup="dialog">' +
          esc(t.filterBtn(activeFilterCount)) +
        "</button>" +
        toggle("code", t.hasCode) +
        toggle("papers", t.papersOnly) +
        toggle("discussed", t.discussed) +
        activeTagChip +
        '<div class="sp">' +
          '<label class="sortl"><span class="vh">' + esc(t.issuePick) + "</span>" +
            '<select id="issue-select">' + archiveOpts + "</select></label>" +
          '<label class="sortl"><span>' + esc(t.sortLbl) + "</span>" +
            '<select id="sort">' +
              '<option value="score"' + (state.sort === "score" ? " selected" : "") + ">" + esc(t.sorts.score) + "</option>" +
              '<option value="community"' + (state.sort === "community" ? " selected" : "") + ">" + esc(t.sorts.community) + "</option>" +
              '<option value="source"' + (state.sort === "source" ? " selected" : "") + ">" + esc(t.sorts.source) + "</option>" +
            "</select>" +
          "</label>" +
          '<a href="' + esc(rssHref) + '" class="feedl">Atom ↗</a>' +
          '<span class="count">' + esc(t.count(shownCount, totalCount)) + "</span>" +
        "</div>" +
      "</div>"
    );
  }

  function dateline(item, opts) {
    var t = tr();
    var a = getArea(item.area);
    var parts = [];
    if (opts.seq) parts.push('<span class="rn">' + pad2(opts.seq) + "</span>");
    if (opts.area) {
      parts.push('<a class="rn" href="' + hrefFor("area", a.slug) + '" data-area="' + esc(a.slug) + '" title="' + esc(areaTitle(a)) + '">' + esc(a.numeral) + "</a>");
    }
    parts.push(sourceHtml(item.source_name));
    if (opts.badges !== false) {
      if (item.is_top_pick && opts.pick !== false) parts.push('<span class="badge seal">' + esc(t.topPickBadge) + "</span>");
      if (item.is_paper) parts.push('<span class="badge">' + esc(t.paperBadge) + "</span>");
      if (item.links && item.links.code_url) parts.push('<span class="badge">' + esc(t.codeBadge) + "</span>");
    }
    var sc = shownScores(item).final;
    if (opts.score && sc !== null) parts.push("<span>" + esc(t.scoreLbl) + " " + fmt1(sc) + "</span>");
    parts.push(qualityMarks(item));
    return '<p class="dl">' + parts.join("") + "</p>";
  }

  function saveButton(item, withText) {
    var t = tr();
    var isSaved = !!state.savedMap[item.id];
    return '<button type="button" class="' + (withText ? "lnk" : "act save") + '" data-save="' + esc(item.id) + '" aria-pressed="' + (isSaved ? "true" : "false") +
      (withText ? "" : '" aria-label="' + esc(isSaved ? t.unsaveTip : t.saveTip)) + '" title="' + esc(isSaved ? t.unsaveTip : t.saveTip) + '">' +
      (isSaved ? "★" : "☆") + (withText ? " " + esc(isSaved ? t.savedShort : t.saveShort) : "") + "</button>";
  }

  function cmpButton(item) {
    var t = tr();
    var isCmp = state.cmpIds.indexOf(item.id) !== -1;
    return '<button type="button" class="act" data-cmp="' + esc(item.id) + '" aria-pressed="' + (isCmp ? "true" : "false") + '">' +
      esc(isCmp ? t.cmpOn : t.cmpBtn) + "</button>";
  }

  function buildRecHtml(item, seqIndex, opts) {
    opts = opts || {};
    var t = tr();
    var list = !!opts.list;
    var level = opts.level || (list ? 2 : 3);
    var isSeen = !!state.seenMap[item.id];
    var primaryUrl = safeUrl(item.url);
    var links = item.links || {};
    var tech = list ? techSummary(item) : "";

    var acts = [];
    acts.push('<a href="' + hrefFor("item", item.id) + '" class="act go" data-item="' + esc(item.id) + '">' + esc(t.analysis) + "</a>");
    if (primaryUrl !== "#") acts.push('<a href="' + esc(primaryUrl) + '" target="_blank" rel="noopener" class="act">' + esc(t.sourceExt) + "</a>");
    if (list) {
      if (links.pdf_url) acts.push('<a href="' + esc(safeUrl(links.pdf_url)) + '" target="_blank" rel="noopener" class="act">PDF</a>');
      if (links.html_ar5iv_url) acts.push('<a href="' + esc(safeUrl(links.html_ar5iv_url)) + '" target="_blank" rel="noopener" class="act">ar5iv</a>');
      if (links.code_url) acts.push('<a href="' + esc(safeUrl(links.code_url)) + '" target="_blank" rel="noopener" class="act">' + esc(t.codeBadge) + "</a>");
      if (primaryUrl !== "#") acts.push('<a href="' + esc(waybackUrl(item.url)) + '" target="_blank" rel="noopener" class="act">' + esc(t.archiveLbl) + "</a>");
    }
    if (list) acts.push(cmpButton(item));
    acts.push(saveButton(item));

    var tagsHtml = list && item.tags && item.tags.length
      ? '<p class="tags">' + item.tags.map(function (tg) {
          return '<button type="button" data-tag="' + esc(tg) + '" aria-pressed="' + (state.tag === tg ? "true" : "false") + '">#' + esc(tg) + "</button>";
        }).join("") + "</p>"
      : "";

    var head = '<h' + level + langAttr(item) + ' class="hl' + (list ? "" : " clamp4") + '"><a class="name" href="' + hrefFor("item", item.id) + '" data-item="' + esc(item.id) + '">' +
      formatMathHtml(cleanHeadline(item)) + "</a></h" + level + ">";

    var body =
      dateline(item, { seq: list ? 0 : seqIndex, area: !!opts.area, score: list }) +
      head +
      dekHtml(item, list ? "clamp5" : "clamp4") +
      (tech
        ? '<details class="tech"><summary>' + esc(t.techLbl) + '</summary><div class="tech-b">' + formatMathHtml(tech) + "</div></details>"
        : "") +
      tagsHtml +
      '<div class="rec-f">' + acts.join("") + "</div>";

    return (
      '<article class="rec' + (isSeen ? " seen" : "") + '" data-item-id="' + esc(item.id) + '">' +
        (list ? '<div class="fol" aria-hidden="true">' + pad2(seqIndex) + '</div><div class="rb">' + body + "</div>" : body) +
      "</article>"
    );
  }

  function storyHtml(item, cls, level, opts) {
    var t = tr();
    var a = getArea(item.area);
    return (
      '<article class="' + cls + '">' +
        '<p class="dl"><a class="rn" href="' + hrefFor("area", a.slug) + '" data-area="' + esc(a.slug) + '">' + esc(a.numeral + " · " + areaShort(a)) + "</a>" +
          sourceHtml(item.source_name) +
          (item.is_paper ? '<span class="badge">' + esc(t.paperBadge) + "</span>" : "") +
          qualityMarks(item) +
        "</p>" +
        "<h" + level + langAttr(item) + ' class="hl' + (opts.clampHead ? " " + opts.clampHead : "") + '"><a href="' + hrefFor("item", item.id) + '" data-item="' + esc(item.id) + '">' +
          formatMathHtml(cleanHeadline(item)) + "</a></h" + level + ">" +
        dekHtml(item, opts.clampDek) +
      "</article>"
    );
  }

  function areaShort(a) {
    return state.lang === "tr" ? (a.short_tr || a.tr) : (a.short_en || a.en);
  }

  // --- Main View Renderers ---------------------------------------------------------
  function renderHomeView(mainEl) {
    var t = tr();
    var allItems = state.issue.items || [];
    var stats = state.issue.stats || {};

    var picks = frontPagePicks(allItems);
    var lead = picks[0];
    var seconds = picks.slice(1, 3);
    var briefs = picks.slice(3, FRONT_PAGE_SLOTS);
    var onFront = {};
    picks.slice(0, FRONT_PAGE_SLOTS).forEach(function (it) { onFront[it.id] = true; });

    var frontHtml = "";
    if (lead) {
      frontHtml =
        '<section class="front" aria-labelledby="h-front">' +
          '<h2 class="kicker" id="h-front">' + esc(t.frontHead) + "<span>" + esc(t.frontNote(Math.min(picks.length, FRONT_PAGE_SLOTS))) + "</span></h2>" +
          '<div class="front-grid' + (seconds.length ? "" : " solo") + '">' +
            storyHtml(lead, "lead", 3, { clampHead: "clamp5", clampDek: "clamp5" }) +
            (seconds.length
              ? '<div class="seconds">' + seconds.map(function (it) {
                  return storyHtml(it, "second", 3, { clampHead: "clamp4", clampDek: "clamp4" });
                }).join("") + "</div>"
              : "") +
          "</div>" +
          (briefs.length
            ? '<ol class="briefs">' + briefs.map(function (it) {
                return "<li class=\"brief\">" + storyHtml(it, "brief-a", 3, { clampHead: "clamp4", clampDek: "clamp3" }) + "</li>";
              }).join("") + "</ol>"
            : "") +
        "</section>";
    }

    var tally = '<p class="tally">' + t.tally(stats.raw_items_scanned || 0, stats.sources_checked || 0, allItems.length, stats.top_picks_count || 0) + "</p>";

    var tryChips = t.tryQs.map(function (q) {
      return '<a class="chip" href="' + hrefFor("q", q) + '" data-q="' + esc(q) + '">' + esc(q) + "</a>";
    }).join("");

    var fxHtml = AREAS.map(function (a) {
      var cnt = allItems.filter(function (i) { return i.area === a.slug; }).length;
      return (
        '<li><a class="fx-a" href="' + hrefFor("area", a.slug) + '" data-area="' + esc(a.slug) + '">' +
          '<span class="fx-n">' + esc(a.numeral) + "</span>" +
          '<span class="fx-t">' + esc(areaTitle(a)) + "</span>" +
          '<span class="fx-c">' + esc(t.recCount(cnt)) + "</span>" +
        "</a></li>"
      );
    }).join("");

    var canonCount = state.canonicalTags.length || 74;
    var indexHtml =
      '<section class="index" aria-labelledby="h-fx">' +
        '<h2 class="kicker" id="h-fx">' + esc(t.fxHead) + "<span>" + esc(t.fxNote(AREAS.length, canonCount)) + "</span></h2>" +
        '<ol class="fx">' + fxHtml + "</ol>" +
        '<p class="tryq"><span>' + esc(t.tryLbl) + "</span>" + tryChips + "</p>" +
      "</section>";

    var seq = 1;
    state.visibleItems = [];
    state.kbIndex = -1;
    var areasHtml = AREAS.map(function (a) {
      var areaItems = allItems.filter(function (i) { return i.area === a.slug; });
      if (!areaItems.length) return "";
      // Items already on the front page are not repeated in their field's preview.
      var preview = areaItems.filter(function (i) { return !onFront[i.id]; }).slice(0, 3);
      return (
        '<section class="area" id="sec-' + esc(a.slug) + '" aria-labelledby="h-' + esc(a.slug) + '">' +
          '<header class="area-h">' +
            '<span class="area-n" aria-hidden="true">' + esc(a.numeral) + "</span>" +
            '<h2 class="area-t" id="h-' + esc(a.slug) + '"><a href="' + hrefFor("area", a.slug) + '" data-area="' + esc(a.slug) + '">' + esc(areaTitle(a)) + "</a></h2>" +
            '<p class="area-d">' + esc(areaDesc(a)) + "</p>" +
            '<a class="area-more" href="' + hrefFor("area", a.slug) + '" data-area="' + esc(a.slug) + '">' + esc(t.seeAreaAll(areaItems.length)) + "</a>" +
          "</header>" +
          (preview.length
            ? '<div class="cols3">' + preview.map(function (item) {
                state.visibleItems.push(item);
                return buildRecHtml(item, seq++, { level: 3 });
              }).join("") + "</div>"
            : "") +
        "</section>"
      );
    }).join("");

    // Nothing left to list: the note and the way back are the whole page.
    if (state.issue.correction && !allItems.length) {
      mainEl.innerHTML = '<div class="home">' + oldIssueBar() + correctionBox() + "</div>";
      return;
    }

    mainEl.innerHTML =
      '<div class="home">' +
        oldIssueBar() +
        correctionBox() +
        qualityLine() +
        frontHtml +
        tally +
        indexHtml +
        areasHtml +
        '<p class="allbtn"><a class="btn" href="' + hrefFor("all", "1") + '" data-all="1">' + esc(t.seeFullList(allItems.length)) + "</a></p>" +
      "</div>";
  }

  function renderCompareView(mainEl) {
    var t = tr();
    var allItems = state.issue.items || [];
    var cmpItems = state.cmpIds
      .map(itemById)
      .filter(Boolean);

    if (cmpItems.length === 0) {
      state.comparing = false;
      renderAll();
      return;
    }
    if (state.issue.__lite) ensureFull();
    ensureForeignDetail(cmpItems);

    var headCols = cmpItems.map(function (item) {
      var host = extractHost(item.url);
      return (
        '<th scope="col">' +
          '<a href="' + hrefFor("item", item.id) + '" data-item="' + esc(item.id) + '">' +
            formatMathHtml(cleanHeadline(item)) +
          "</a>" +
          '<span class="host">' + esc(item.source_name) + (host ? " · " + esc(host) : "") + "</span>" +
          '<button type="button" class="lnk" data-cmp-remove="' + esc(item.id) + '">✕ ' + esc(t.cmpRemove) + "</button>" +
        "</th>"
      );
    }).join("");

    function rowHtml(label, cellFn) {
      if (cmpItems.every(function (item) { return !cellFn(item); })) return "";
      return (
        '<tr><th scope="row">' + esc(label) + "</th>" +
        cmpItems.map(function (item) { return "<td>" + (cellFn(item) || "—") + "</td>"; }).join("") +
        "</tr>"
      );
    }

    var rows = [
      rowHtml(t.cmpRows.area, function (item) {
        var aMeta = getArea(item.area);
        return '<span class="rn">' + esc(aMeta.numeral) + "</span> " + esc(areaTitle(aMeta));
      }),
      rowHtml(t.cmpRows.summary, function (item) {
        return formatMathHtml(cardSummary(item));
      }),
      rowHtml(t.cmpRows.problem, function (item) {
        return isExtractive(item) ? "" : formatMathHtml(stripBoilerplate(itemDetailField(item, "problem_context")));
      }),
      rowHtml(t.cmpRows.method, function (item) {
        return isExtractive(item) ? "" : formatMathHtml(stripBoilerplate(itemDetailField(item, "method_architecture")));
      }),
      rowHtml(t.cmpRows.findings, function (item) {
        return isExtractive(item) ? "" : formatMathHtml(itemDetailField(item, "findings_tradeoffs"));
      }),
      rowHtml(t.cmpRows.source, function (item) {
        return esc(item.original_title) + (item.authors && item.authors.length ? '<br><span class="n">' + esc(item.authors.join(", ")) + "</span>" : "");
      }),
      rowHtml(t.cmpRows.links, function (item) {
        var links = item.links || {};
        var primaryUrl = safeUrl(item.url);
        var parts = ['<a href="' + esc(primaryUrl) + '" target="_blank" rel="noopener">' + esc(t.sourceExt) + "</a>"];
        if (links.pdf_url) parts.push('<a href="' + esc(safeUrl(links.pdf_url)) + '" target="_blank" rel="noopener">PDF</a>');
        if (links.code_url) parts.push('<a href="' + esc(safeUrl(links.code_url)) + '" target="_blank" rel="noopener">' + esc(t.codeBadge) + "</a>");
        parts.push('<a href="' + esc(waybackUrl(item.url)) + '" target="_blank" rel="noopener">' + esc(t.archiveLbl) + "</a>");
        return parts.join(" · ");
      }),
      rowHtml(t.cmpRows.tags, function (item) {
        return (item.tags || []).map(function (tg) { return "#" + esc(tg); }).join(" · ");
      })
    ].join("");

    mainEl.innerHTML =
      '<div class="fieldpage">' +
        '<p class="crumb"><a href="' + homeHref() + '" data-home="1">' + esc(t.fxHead) + "</a><b>›</b>" + esc(t.cmpTitle) + "</p>" +
        '<h1 class="ph">' + esc(t.cmpTitle) + ' <span class="n">' + cmpItems.length + "</span></h1>" +
        '<div class="cmpwrap" tabindex="0" role="region" aria-label="' + esc(t.cmpTitle) + '"><table class="cmp">' +
          '<thead><tr><td></td>' + headCols + "</tr></thead>" +
          "<tbody>" + rows + "</tbody>" +
        "</table></div>" +
      "</div>";
  }

  function emptyStateHtml() {
    var t = tr();
    if (state.savedOnly) {
      return '<div class="none"><h2>' + esc(t.saved) + "</h2><p>" + esc(t.savedEmpty) + "</p></div>";
    }
    var tryChips = t.tryQs.slice(0, 6).map(function (q) {
      return '<a class="chip" href="' + hrefFor("q", q) + '" data-q="' + esc(q) + '">' + esc(q) + "</a>";
    }).join("");
    var q = state.query.trim();
    var waiting = q && state.issue.__lite;
    return (
      '<div class="none">' +
        "<h2>" + esc(waiting ? t.searching : t.emptyTitle) + "</h2>" +
        (q
          ? "<p>" + t.emptyQuery('<span class="q">' + esc(q) + "</span>") + "</p>"
          : "<p>" + esc(t.empty) + "</p>") +
        '<div class="acts2">' +
          (q ? '<button type="button" class="btn primary" data-clear-search="1">' + esc(t.clearSearch) + "</button>" : "") +
          '<a class="btn' + (q ? "" : " primary") + '" href="' + homeHref() + '" data-home="1">' + esc(t.clear) + "</a>" +
          '<a class="btn" href="' + hrefFor("all", "1") + '" data-all="1">' + esc(t.allDispatchesTitle) + "</a>" +
        "</div>" +
        '<p class="tryq"><span>' + esc(t.tryLbl) + "</span>" + tryChips + "</p>" +
        '<p class="hint">' + esc(t.searchHint) + "</p>" +
      "</div>"
    );
  }

  function renderNoticeView(mainEl) {
    var t = tr();
    var n = t.notices[state.notice.kind];
    var day = state.notice.date ? longDate(state.notice.date, false) : "";
    document.title = n.title + " — Ahbar";
    state.visibleItems = [];
    mainEl.innerHTML =
      (state.notice.kind === "item-missing" ? correctionBox() : "") +
      '<div class="none" role="alert"><h1>' + esc(n.title) + "</h1><p>" + esc(n.text(day)) + '</p><div class="acts2">' +
        (state.notice.kind === "issue-failed" ? '<button type="button" class="btn primary" data-retry="1">' + esc(t.retry) + "</button>" : "") +
        (state.notice.kind === "item-missing"
          ? '<a class="btn primary" href="' + hrefFor("all", "1") + '" data-all="1">' + esc(t.noticeAll(day)) + "</a>"
          : "") +
        '<a class="btn" href="./" data-latest="1">' + esc(t.goLatest) + "</a>" +
      "</div></div>";
  }

  // Shown on every page of an older issue, so nobody mistakes it for today's.
  function oldIssueBar() {
    var date = currentIssueDate();
    if (!date) return "";
    var t = tr();
    return '<p class="oldbar"><span>' + esc(t.oldIssue(longDate(date, false))) + '</span> <a href="./" data-latest="1">' + esc(t.goLatest) + "</a></p>";
  }

  // An issue whose records were withdrawn says so wherever it is opened.
  function correctionBox() {
    var c = state.issue && state.issue.correction;
    if (!c) return "";
    var trk = state.lang === "tr";
    return '<div class="none correction" role="note"><h2>' + (trk ? "Düzeltme" : "Correction") + "</h2><p>" +
      esc(trk ? c.note_tr : c.note_en) + "</p></div>";
  }

  function renderFilteredView(mainEl) {
    var t = tr();
    var allItems = state.issue.items || [];
    var filtered = getFilteredItems();
    state.visibleItems = filtered;
    state.kbIndex = -1;

    var crumbHome = '<p class="crumb"><a href="' + homeHref() + '" data-home="1">' + esc(t.fxHead) + "</a><b>›</b>";
    var headerHtml = "";
    // Filters and search have nothing to work on in a withdrawn issue.
    if (state.issue.correction && !allItems.length && !state.savedOnly) {
      document.title = (state.lang === "tr" ? "Düzeltme" : "Correction") + " — Ahbar";
      mainEl.innerHTML = '<div class="fieldpage">' + oldIssueBar() + correctionBox() + "</div>";
      return;
    }
    if (state.savedOnly) {
      var shelfBar = filtered.length > 0
        ? '<div class="shelfx"><button type="button" class="btn" id="copy-shelf-btn">' + esc(t.shareShelfBtn) + "</button></div>"
        : "";
      headerHtml = crumbHome + esc(t.saved) + "</p>" +
        '<h1 class="ph">' + esc(t.saved) + ' <span class="n">' + filtered.length + "</span></h1>" + shelfBar;
      document.title = t.saved + " — Ahbar";
    } else if (state.area) {
      var aMeta = getArea(state.area);
      headerHtml = crumbHome + esc(aMeta.numeral + " · " + areaTitle(aMeta)) + (state.tag ? "<b>›</b>#" + esc(state.tag) : "") + "</p>" +
        '<h1 class="ph"><span class="rn">' + esc(aMeta.numeral) + "</span> " + esc(areaTitle(aMeta)) + "</h1>" +
        '<p class="lede">' + esc(areaDesc(aMeta)) + "</p>";
      document.title = areaTitle(aMeta) + " — Ahbar";
    } else if (state.tag) {
      headerHtml = crumbHome + "#" + esc(state.tag) + "</p>" + '<h1 class="ph">#' + esc(state.tag) + "</h1>";
      document.title = "#" + state.tag + " — Ahbar";
    } else if (state.query) {
      headerHtml = crumbHome + "“" + esc(state.query) + "”</p>" +
        '<h1 class="ph">“' + esc(state.query) + '” <span class="n">' + filtered.length + "</span></h1>";
      document.title = "“" + state.query + "” — Ahbar";
    } else {
      headerHtml = crumbHome + esc(t.allDispatchesTitle) + "</p>" +
        '<h1 class="ph">' + esc(t.allDispatchesTitle) + ' <span class="n">' + filtered.length + "</span></h1>";
      document.title = t.allDispatchesTitle + " — Ahbar";
    }

    var listHtml = filtered.length === 0
      ? emptyStateHtml()
      : '<div class="list">' + filtered.map(function (item, idx) {
          return buildRecHtml(item, idx + 1, { list: true, area: !state.area, level: 2 });
        }).join("") + "</div>";

    mainEl.innerHTML =
      '<div class="fieldpage">' +
        oldIssueBar() +
        correctionBox() +
        headerHtml +
        (state.savedOnly ? "" : buildToolbarHtml(filtered.length, allItems.length)) +
        listHtml +
      "</div>";

    if (!state.savedOnly) announce(t.count(filtered.length, allItems.length));

    var copyShelfBtn = document.getElementById("copy-shelf-btn");
    if (copyShelfBtn) {
      copyShelfBtn.onclick = function () {
        var ids = filtered.map(function (i) { return i.id; }).join(",");
        var shareUrl = window.location.origin + window.location.pathname + "?s=" + encodeURIComponent(ids);
        copyText(shareUrl).then(function () {
          copyShelfBtn.textContent = t.shareShelfCopied;
          setTimeout(function () { copyShelfBtn.textContent = t.shareShelfBtn; }, 1800);
        });
      };
    }
  }

  function copyText(text) {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      return navigator.clipboard.writeText(text).catch(function () { return fallbackCopy(text); });
    }
    return Promise.resolve(fallbackCopy(text));
  }

  function fallbackCopy(text) {
    var ta = document.createElement("textarea");
    ta.value = text;
    ta.setAttribute("readonly", "");
    ta.className = "vh";
    document.body.appendChild(ta);
    ta.select();
    try { document.execCommand("copy"); } catch (_) {}
    document.body.removeChild(ta);
  }

  function buildCoinsTitle(item) {
    var params = [
      "ctx_ver=Z39.88-2004",
      "rft_val_fmt=info%3Aofi%2Ffmt%3Akev%3Amtx%3Ajournal",
      "rft.genre=article",
      "rft.atitle=" + encodeURIComponent(item.original_title || item.headline || ""),
      "rft.jtitle=" + encodeURIComponent(item.source_name || "Ahbar"),
      "rft.date=" + encodeURIComponent(item.issue_date || ""),
      "rft_id=" + encodeURIComponent(item.url || "")
    ];
    if (item.authors && item.authors.length) {
      item.authors.forEach(function (au) {
        params.push("rft.au=" + encodeURIComponent(au));
      });
    }
    return params.join("&");
  }

  function updateAcademicMeta(item) {
    clearAcademicMeta();
    var head = document.head;
    if (!head) return;
    function addMeta(name, val) {
      if (!val) return;
      var m = document.createElement("meta");
      m.setAttribute("name", name);
      m.setAttribute("content", val);
      m.setAttribute("data-academic", "1");
      head.appendChild(m);
    }
    addMeta("citation_title", item.original_title || item.headline);
    addMeta("citation_publication_date", item.issue_date || "");
    addMeta("citation_journal_title", "Ahbar — " + (item.source_name || "Scientific Dispatch"));
    addMeta("citation_public_url", item.url);
    if (item.authors && item.authors.length) {
      item.authors.forEach(function (au) {
        addMeta("citation_author", au);
      });
    }
    var links = item.links || {};
    if (links.pdf_url) addMeta("citation_pdf_url", links.pdf_url);
    if (item.url && item.url.indexOf("arxiv.org") !== -1) {
      var arx = item.url.replace(/^.*\/abs\//, "").replace(/^.*\/pdf\//, "").replace(/\.pdf$/, "");
      if (arx) addMeta("citation_arxiv_id", arx);
    }
  }

  function clearAcademicMeta() {
    var existing = document.querySelectorAll('meta[data-academic="1"]');
    for (var i = 0; i < existing.length; i++) {
      existing[i].parentNode.removeChild(existing[i]);
    }
  }

  function renderDetailView(mainEl, item) {
    var t = tr();
    state.seenMap[item.id] = Date.now();
    saveJson(STORAGE_KEYS.seen, state.seenMap);
    updateAcademicMeta(item);

    var aMeta = getArea(item.area);
    var links = item.links || {};
    var detail = item.detail || null;
    var isForeign = issueDateOfItem(item.id) !== state.issue.date;
    var waiting = !detail && (isForeign ? ensureForeignDetail([item]).length > 0 : state.issue.__lite);
    if (waiting && !isForeign) ensureFull();
    detail = detail || {};
    var primaryUrl = safeUrl(item.url);
    var host = extractHost(primaryUrl);
    var headline = cleanHeadline(item);
    document.title = headline.replace(/\$/g, "") + " — Ahbar";

    function ext(url, label) {
      var u = safeUrl(url);
      return url && u !== "#" ? '<a class="lnk" href="' + esc(u) + '" target="_blank" rel="noopener">' + esc(label) + " ↗</a>" : "";
    }
    var visitHtml =
      '<div class="visit">' +
        (primaryUrl !== "#" ? '<a class="btn primary" href="' + esc(primaryUrl) + '" target="_blank" rel="noopener">' + esc(t.openSource) + " ↗</a>" : "") +
        ext(links.pdf_url, "PDF") +
        ext(links.html_ar5iv_url, "HTML (ar5iv)") +
        ext(links.code_url, t.openCode) +
        ext(links.discussion_url, links.discussion_label || t.discussion) +
        (primaryUrl !== "#" ? ext(waybackUrl(item.url), t.openArchive) : "") +
      "</div>";
    var toolsHtml =
      '<div class="tools">' +
        saveButton(item, true) +
        cmpButton(item).replace('class="act"', 'class="lnk"') +
        '<button type="button" class="lnk" id="copy-md-btn">' + esc(t.copyMd) + "</button>" +
        (detail.bibtex ? '<button type="button" class="lnk" id="copy-bib-btn">' + esc(t.copyBib) + "</button>" : "") +
      "</div>";

    var tagsHtml = (item.tags || []).map(function (tg) {
      return '<button type="button" data-tag="' + esc(tg) + '">#' + esc(tg) + "</button>";
    }).join("");

    var m = item.metrics || {};
    var s = shownScores(item);
    var scores = [
      s.final !== null ? t.scoreLbl + " <b>" + fmt1(s.final) + "</b>" : "",
      s.novelty !== null ? t.noveltyLbl + " <b>" + fmt1(s.novelty) + "</b>" : "",
      s.rigor !== null ? t.rigorLbl + " <b>" + fmt1(s.rigor) + "</b>" : "",
      m.community_points ? t.pointsLbl + " <b>" + esc(m.community_points) + "</b>" : "",
      m.citation_count ? esc(t.citationsLbl) + " <b>" + esc(m.citation_count) + "</b>" + (m.influential_citations ? " (" + esc(m.influential_citations) + " " + esc(t.influentialLbl) + ")" : "") : "",
      m.cross_source_count > 1 ? t.crossLbl + " <b>" + esc(m.cross_source_count) + "</b>" : ""
    ].filter(Boolean).map(function (x) { return "<span>" + x + "</span>"; }).join("");

    var extractive = isExtractive(item);
    var simple = cardSummary(item);
    // The excerpt is usually the abstract's first sentence; do not print it twice.
    if (dekAddsNothing(simple, headline) ||
        (isExtractive(item) && String(detail.abstract_excerpt || "").indexOf(simple.replace(/…$/, "")) === 0)) simple = "";
    var tech = techSummary(item);

    function section(title, text) {
      text = String(text || "").trim();
      if (!text || text === simple || text === tech) return "";
      return '<section class="sec"><h2>' + esc(title) + "</h2><p>" + formatMathHtml(text) + "</p></section>";
    }

    var sectionsHtml = extractive ? "" : waiting
      ? '<p class="sec" role="status">' + esc(t.loadingDetail) + "</p>"
      : section(t.sec1, stripBoilerplate(itemDetailField(item, "problem_context"))) +
        section(t.sec2, stripBoilerplate(itemDetailField(item, "method_architecture"))) +
        section(t.sec3, itemDetailField(item, "findings_tradeoffs"));

    var clusters = (links.clustered_sources || []).filter(function (cs) { return cs && cs.url && safeUrl(cs.url) !== primaryUrl; });
    var clusteredHtml = clusters.length
      ? '<section class="sec"><h2>' + esc(t.clusteredHead) + '</h2><ul class="vs">' +
          clusters.map(function (cs) {
            return "<li>" +
              '<a href="' + esc(safeUrl(cs.url)) + '" target="_blank" rel="noopener">' + esc(cs.title || cs.source_name) + " ↗</a>" +
              '<span class="ax">' + esc(cs.source_name) + (cs.points ? " · " + esc(cs.points) + " pts" : "") + "</span>" +
            "</li>";
          }).join("") +
        "</ul></section>"
      : "";

    var related = (state.issue.items || []).filter(function (o) {
      return o.id !== item.id && (o.area === item.area || (o.tags || []).some(function (tg) { return (item.tags || []).indexOf(tg) !== -1; }));
    }).slice(0, 4);
    var relatedHtml = related.length
      ? '<section class="sec"><h2>' + esc(t.relatedHead) + '</h2><ul class="vs">' +
          related.map(function (r) {
            return "<li>" +
              '<a href="' + hrefFor("item", r.id) + '" data-item="' + esc(r.id) + '">' + formatMathHtml(cleanHeadline(r)) + "</a>" +
              '<span class="ax">' + esc(r.source_name) + "</span>" +
            "</li>";
          }).join("") +
        "</ul></section>"
      : "";

    var metaRows = [];
    if (item.original_title && item.original_title !== headline) {
      metaRows.push('<div class="row"><span><b>' + esc(t.origTitle) + ":</b> " + formatMathHtml(item.original_title) + "</span></div>");
    }
    if (item.authors && item.authors.length) {
      metaRows.push('<div class="row"><span><b>' + esc(t.authorsLbl) + ":</b> " + esc(item.authors.join(", ")) + "</span></div>");
    }
    if (detail.author_institutions && detail.author_institutions.length) {
      metaRows.push('<div class="row"><span><b>' + esc(t.institutionsLbl) + ":</b> " + esc(detail.author_institutions.join(", ")) + "</span></div>");
    }
    metaRows.push('<div class="row">' + (host ? "<span>" + esc(host) + "</span>" : "") +
      (item.published_at ? "<span>" + esc(longDate(item.published_at, false)) + "</span>" : "") + "</div>");

    mainEl.innerHTML =
      '<div class="one">' +
        (state.issue.items.indexOf(item) !== -1 ? oldIssueBar() : "") +
        '<p class="crumb">' +
          '<a href="' + homeHref() + '" data-home="1">' + esc(t.fxHead) + "</a><b>›</b>" +
          '<a href="' + hrefFor("area", aMeta.slug) + '" data-area="' + esc(aMeta.slug) + '">' + esc(aMeta.numeral + " · " + areaTitle(aMeta)) + "</a>" +
        "</p>" +
        '<article class="art" data-item-id="' + esc(item.id) + '">' +
          '<span class="Z3988" title="' + esc(buildCoinsTitle(item)) + '"></span>' +
          dateline(item, { area: false, pick: true }) +
          '<h1 class="art-h"' + langAttr(item) + ">" + (primaryUrl !== "#"
            ? '<a href="' + esc(primaryUrl) + '" target="_blank" rel="noopener">' + formatMathHtml(headline) + "</a>"
            : formatMathHtml(headline)) + "</h1>" +
          '<div class="art-meta">' + metaRows.join("") + "</div>" +
          (extractive ? '<p class="art-note">' + esc(simple || detail.abstract_excerpt ? t.extractiveNote : t.noSummaryNote) + "</p>" : "") +
          (simple ? '<p class="art-dek"' + langAttr(item) + ">" + formatMathHtml(simple) + "</p>" : "") +
          (tech ? '<div class="art-tech"><span class="lbl">' + esc(t.techLbl) + "</span>" + formatMathHtml(tech) + "</div>" : "") +
          visitHtml +
          toolsHtml +
          (scores ? '<p class="scores">' + scores + "</p>" : "") +
          (tagsHtml ? '<p class="tags">' + tagsHtml + "</p>" : "") +
          sectionsHtml +
          (detail.abstract_excerpt
            ? '<details class="abs"' + (extractive ? " open" : "") + "><summary>" + esc(t.absHead) + '</summary><p lang="' + textLang(detail.abstract_excerpt) + '">' + formatMathHtml(detail.abstract_excerpt) + "</p></details>"
            : "") +
          (detail.bibtex ? '<section class="sec"><h2>BibTeX</h2><pre class="bibtex-pre">' + esc(detail.bibtex) + "</pre></section>" : "") +
          clusteredHtml +
          relatedHtml +
          '<p class="onemore"><a class="btn" href="' + hrefFor("area", aMeta.slug) + '" data-area="' + esc(aMeta.slug) + '">' + esc(t.backArea) + "</a></p>" +
        "</article>" +
      "</div>";

    var copyBibBtn = document.getElementById("copy-bib-btn");
    if (copyBibBtn && detail.bibtex) {
      copyBibBtn.onclick = function () {
        copyText(detail.bibtex).then(function () {
          copyBibBtn.textContent = t.copied;
          setTimeout(function () { copyBibBtn.textContent = t.copyBib; }, 1600);
        });
      };
    }
    var copyMdBtn = document.getElementById("copy-md-btn");
    if (copyMdBtn) {
      copyMdBtn.onclick = function () {
        copyText(formatMarkdown(item)).then(function () {
          copyMdBtn.textContent = t.copied;
          setTimeout(function () { copyMdBtn.textContent = t.copyMd; }, 1600);
        });
      };
    }
  }

  function renderAll() {
    if (!state.issue) return;
    renderChrome();
    var mainEl = document.getElementById("list");
    if (!mainEl) return;

    if (state.comparing && state.cmpIds.length > 0) {
      renderCompareView(mainEl);
      document.title = tr().cmpTitle + " — Ahbar";
      return;
    }

    if (!state.notice && state.activeItemId) {
      var found = itemById(state.activeItemId);
      if (found) {
        renderDetailView(mainEl, found);
        bindToolbarEvents();
        return;
      }
      state.notice = { kind: "item-missing", date: state.issue.date };
    }

    clearAcademicMeta();

    if (state.notice) {
      renderNoticeView(mainEl);
      return;
    }

    if (isAtHome()) {
      document.title = "Ahbar — " + tr().issueLbl(state.issue.issue_number) + " · " + longDate(state.issue.date, false);
      renderHomeView(mainEl);
    } else {
      if (state.query.trim() && state.issue.__lite) ensureFull();
      renderFilteredView(mainEl);
    }

    bindToolbarEvents();
  }

  function bindToolbarEvents() {
    var issSel = document.getElementById("issue-select");
    if (issSel) {
      issSel.onchange = function () {
        loadIssueDate(issSel.value);
      };
    }
    var sortSel = document.getElementById("sort");
    if (sortSel) {
      sortSel.onchange = function () {
        state.sort = sortSel.value;
        renderAll();
      };
    }
    var openFiltBtn = document.getElementById("open-filt-btn");
    if (openFiltBtn) {
      openFiltBtn.onclick = openFilterDialog;
    }
  }

  // --- Dialogs: focus trap + focus return -------------------------------------------
  // showModal() already makes the page inert; we additionally keep Tab/Shift+Tab inside
  // the dialog, close on backdrop click, and return focus to the element that opened it.
  var FOCUSABLE = 'a[href],button:not([disabled]),input:not([disabled]):not([tabindex="-1"]),select:not([disabled]),textarea:not([disabled]),[tabindex]:not([tabindex="-1"])';

  function focusables(dlg) {
    return Array.prototype.filter.call(dlg.querySelectorAll(FOCUSABLE), function (el) {
      return el.offsetParent !== null || el === document.activeElement;
    });
  }

  function wireDialog(dlg) {
    if (!dlg || dlg.__wired) return;
    dlg.__wired = true;
    dlg.addEventListener("keydown", function (e) {
      if (e.key !== "Tab") return;
      var els = focusables(dlg);
      if (!els.length) {
        e.preventDefault();
        return;
      }
      var first = els[0];
      var last = els[els.length - 1];
      if (e.shiftKey && (document.activeElement === first || !dlg.contains(document.activeElement))) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && (document.activeElement === last || !dlg.contains(document.activeElement))) {
        e.preventDefault();
        first.focus();
      }
    });
    dlg.addEventListener("click", function (e) {
      if (e.target !== dlg) return;
      var r = dlg.getBoundingClientRect();
      var inside = e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom;
      if (!inside) dlg.close();
    });
    dlg.addEventListener("close", function () {
      var back = dlg.__returnTo;
      dlg.__returnTo = null;
      if (back && document.contains(back) && typeof back.focus === "function") {
        back.focus({ preventScroll: true });
      }
    });
  }

  function openDialog(dlg, initial) {
    if (!dlg) return;
    wireDialog(dlg);
    if (dlg.open) return;
    var active = document.activeElement;
    if (active && active.offsetParent === null) active = document.getElementById("morebtn"); // its menu just closed
    dlg.__returnTo = active && active !== document.body ? active : document.getElementById("q");
    dlg.showModal();
    var target = initial || focusables(dlg)[0];
    if (target) target.focus();
  }

  function openFilterDialog() {
    var dlg = document.getElementById("filt");
    var body = document.getElementById("f-body");
    if (!dlg || !body || !state.issue) return;
    var t = tr();

    var allItems = state.issue.items || [];
    var tagCounts = {};
    allItems.forEach(function (i) {
      if (!state.area || i.area === state.area) {
        (i.tags || []).forEach(function (tg) {
          tagCounts[tg] = (tagCounts[tg] || 0) + 1;
        });
      }
    });
    var sortedTags = Object.keys(tagCounts).sort(function (a, b) {
      return tagCounts[b] - tagCounts[a] || a.localeCompare(b);
    });

    var ft = document.getElementById("f-title");
    if (ft) ft.textContent = t.filterTitle;
    var fc = document.getElementById("f-clear");
    if (fc) fc.textContent = t.clear;

    body.innerHTML =
      '<div class="fg">' +
        '<p class="fk">' + esc(t.tagsHead) + "</p>" +
        '<div class="cs">' +
          (sortedTags.length
            ? sortedTags.map(function (tg) {
                var on = state.tag === tg;
                return '<button type="button" class="chip" aria-pressed="' + (on ? "true" : "false") + '" data-dlg-tag="' + esc(tg) + '">#' + esc(tg) + ' <span class="c">' + tagCounts[tg] + "</span></button>";
              }).join("")
            : "<p>" + esc(t.empty) + "</p>") +
        "</div>" +
      "</div>";

    openDialog(dlg);
  }

  // Resolves { ok, status, body }; a hung request counts as failed after 15 s.
  function postApi(path, headers, body) {
    var ctl = typeof AbortController === "function" ? new AbortController() : null;
    var timer = setTimeout(function () { if (ctl) ctl.abort(); }, 15000);
    return fetch(CONFIG.apiUrl + path, {
      method: "POST",
      headers: Object.assign({ Accept: "application/json" }, headers),
      body: body,
      signal: ctl ? ctl.signal : undefined
    })
      .then(function (r) {
        return r.json().catch(function () { return {}; }).then(function (j) {
          return { ok: r.ok, status: r.status, body: j && typeof j === "object" ? j : {} };
        });
      })
      .catch(function () { return { ok: false, status: 0, body: {} }; })
      .finally(function () { clearTimeout(timer); });
  }

  // Nothing here says "unsubscribed" unless the service answered that it was.
  function openUnsubDialog(email, token) {
    var dlg = document.getElementById("unsub");
    if (!dlg) return;
    var t = tr();
    var text = document.getElementById("u-text");
    var go = document.getElementById("u-go");
    var close = document.getElementById("u-close");
    var status = unsubState(CONFIG.apiUrl, email.trim(), token.trim());
    document.getElementById("u-title").textContent = t.unsubTitle;
    close.textContent = t.close;
    go.textContent = t.unsubGo;
    go.disabled = false;
    go.hidden = status !== "ask";
    text.textContent = t.unsub[status](email.trim());
    close.onclick = function () { dlg.close(); };
    go.onclick = function () {
      go.disabled = true;
      text.textContent = t.unsub.wait();
      postApi(
        "/api/unsubscribe",
        { "Content-Type": "application/x-www-form-urlencoded" },
        new URLSearchParams({ email: email.trim(), token: token.trim() }).toString()
      ).then(function (r) {
        var done = r.ok && r.body.unsubscribed === true;
        var refused = r.status === 400 || r.status === 403;
        text.textContent = t.unsub[done ? "done" : refused ? "invalid" : "fail"](email.trim());
        go.hidden = done || refused;
        go.disabled = false;
        if (go.hidden) close.focus();
      });
    };
    openDialog(dlg, status === "ask" ? go : close);
  }

  function openSubDialog() {
    var dlg = document.getElementById("sub");
    if (!dlg) return;
    var t = tr();
    var form = document.getElementById("sub-form");
    var off = document.getElementById("sub-off");
    var title = document.getElementById("s-title");
    form.hidden = !SUB_ENABLED;
    off.hidden = SUB_ENABLED;
    title.textContent = SUB_ENABLED ? t.subTitle : t.subOffTitle;
    if (!SUB_ENABLED) {
      var feedUrl = new URL("feed.xml", window.location.href).href;
      off.innerHTML =
        "<p>" + esc(t.subOff) + "</p>" +
        '<div class="feedcopy"><code>' + esc(feedUrl) + '</code><button type="button" class="btn primary" id="copy-feed">' + esc(t.copyFeed) + "</button></div>" +
        "<p>" + esc(t.subOffAreas) + '</p><ul class="feeds">' +
          AREAS.map(function (a) {
            return '<li><a href="feed/area-' + esc(a.slug) + '.xml">' + esc(areaTitle(a)) + "</a></li>";
          }).join("") +
        "</ul>";
      var copyBtn = document.getElementById("copy-feed");
      copyBtn.onclick = function () {
        copyText(feedUrl).then(function () { copyBtn.textContent = t.copied; });
      };
      openDialog(dlg, copyBtn);
      return;
    }
    var emailIn = document.getElementById("sub-email");
    var denSel = document.getElementById("sub-density");
    var modeSel = document.getElementById("sub-mode");
    var freqSel = document.getElementById("sub-freq");
    var langSel = document.getElementById("sub-lang");
    var cfiltSel = document.getElementById("sub-cfilter");

    if (emailIn) emailIn.value = state.subPrefs.email || "";
    if (denSel) denSel.value = state.subPrefs.density || "three-per-area";
    if (modeSel) modeSel.value = state.subPrefs.mode || "standard";
    if (freqSel) freqSel.value = state.subPrefs.frequency || "daily";
    if (langSel) langSel.value = state.subPrefs.lang || state.lang;
    if (cfiltSel) cfiltSel.value = state.subPrefs.content_filter || "all";
    var msg = document.getElementById("sub-msg");
    if (msg) msg.textContent = "";

    renderSubPickers();
    openDialog(dlg, emailIn);
  }

  function renderSubPickers() {
    var ap = document.getElementById("sub-areas-picker");
    var tp = document.getElementById("sub-tags-picker");
    if (ap) {
      ap.innerHTML = AREAS.map(function (a) {
        var on = (state.subPrefs.areas || []).indexOf(a.slug) !== -1;
        return '<button type="button" class="chip" aria-pressed="' + (on ? "true" : "false") + '" data-sub-area="' + esc(a.slug) + '"><span class="rn">' + esc(a.numeral) + "</span> " + esc(areaShort(a)) + "</button>";
      }).join("");
    }
    if (tp) {
      var tags = [
        "llm", "agents", "ml-theory", "compilers", "distributed-systems", "databases", "rust",
        "formal-proofs", "number-theory", "combinatorics", "quantum-computing", "condensed-matter",
        "kernel-os", "computer-architecture", "infosec", "bioinformatics", "genomics-proteins",
        "zkp", "cryptography", "post-quantum", "macroeconomics", "monetary-policy", "quant-finance",
        "geopolitics", "tech-policy", "defense-strategy", "philosophy-of-science", "epistemology", "decision-theory"
      ];
      tp.innerHTML = tags.map(function (tg) {
        var on = (state.subPrefs.tags || []).indexOf(tg) !== -1;
        return '<button type="button" class="chip" aria-pressed="' + (on ? "true" : "false") + '" data-sub-tag="' + esc(tg) + '">#' + esc(tg) + "</button>";
      }).join("");
    }
  }

  var palSel = -1;

  function openCommandPalette() {
    var dlg = document.getElementById("pal");
    var input = document.getElementById("pal-q");
    if (!dlg || !input) return;
    input.placeholder = tr().palPh;
    input.setAttribute("aria-label", tr().palPh);
    input.value = "";
    renderPaletteList("");
    openDialog(dlg, input);
  }

  function paletteOptions() {
    return Array.prototype.slice.call(document.querySelectorAll('#pal-list [role="option"]'));
  }

  function movePalette(delta) {
    var opts = paletteOptions();
    if (!opts.length) return;
    palSel = (palSel + delta + opts.length) % opts.length;
    var input = document.getElementById("pal-q");
    opts.forEach(function (o, i) {
      var on = i === palSel;
      o.setAttribute("aria-selected", on ? "true" : "false");
      if (on) {
        if (input) input.setAttribute("aria-activedescendant", o.id);
        o.scrollIntoView({ block: "nearest" });
      }
    });
  }

  function renderPaletteList(q) {
    var listEl = document.getElementById("pal-list");
    if (!listEl || !state.issue) return;
    var t = tr();
    var clean = foldDiacritics(q.trim());
    var html = "";
    var n = 0;

    var matchedAreas = AREAS.filter(function (a) {
      return !clean || foldDiacritics(areaTitle(a)).indexOf(clean) !== -1 || a.slug.indexOf(clean) !== -1;
    });
    if (matchedAreas.length) {
      html += '<li class="pal-g" role="presentation">' + esc(t.gArea) + "</li>";
      matchedAreas.forEach(function (a) {
        html += '<li role="option" id="pal-o' + (n++) + '" aria-selected="false" data-pal-area="' + esc(a.slug) + '"><span class="rn">' + esc(a.numeral) + '</span> <span class="pl">' + esc(areaTitle(a)) + '</span><span class="ps">' + esc(a.slug) + "</span></li>";
      });
    }

    var matchedItems = (state.issue.items || []).filter(function (i) {
      if (!clean) return i.is_top_pick;
      return foldDiacritics(cleanHeadline(i)).indexOf(clean) !== -1 ||
             foldDiacritics(i.original_title || "").indexOf(clean) !== -1 ||
             (i.tags || []).some(function (tg) { return tg.indexOf(clean) !== -1; });
    }).slice(0, 12);

    if (matchedItems.length) {
      html += '<li class="pal-g" role="presentation">' + esc(t.gRec) + "</li>";
      matchedItems.forEach(function (i) {
        html += '<li role="option" id="pal-o' + (n++) + '" aria-selected="false" data-pal-item="' + esc(i.id) + '"><span class="pl">' + esc(cleanHeadline(i)) + '</span><span class="ps">' + esc(i.source_name) + "</span></li>";
      });
    }

    if (!html) html = '<li class="pal-none" role="presentation">' + esc(t.palNone) + "</li>";
    listEl.innerHTML = html;
    palSel = -1;
    var input = document.getElementById("pal-q");
    if (input) input.removeAttribute("aria-activedescendant");
    if (n) movePalette(1);
  }

  function openKbHelp() {
    var dlg = document.getElementById("kbh");
    var titleEl = document.getElementById("kbh-t");
    var listEl = document.getElementById("kbh-list");
    if (!dlg || !listEl) return;
    var t = tr();
    if (titleEl) titleEl.textContent = t.kbTitle;
    listEl.innerHTML = t.keys.map(function (pair) {
      var keys = pair[0].split(" · ").map(function (k) { return "<kbd>" + esc(k) + "</kbd>"; }).join(" ");
      return "<dt>" + keys + "</dt><dd>" + esc(pair[1]) + "</dd>";
    }).join("");
    openDialog(dlg, document.getElementById("kbh-close"));
  }

  function formatMarkdown(item) {
    var d = item.detail || {};
    var tags = (item.tags || []).map(function (t) { return t.replace(/-/g, "_"); });
    var authorsStr = (item.authors && item.authors.length) ? JSON.stringify(item.authors) : "[]";
    var links = item.links || {};

    var lines = [
      "---",
      "title: " + JSON.stringify(itemHeadline(item)),
      "original_title: " + JSON.stringify(item.original_title || itemHeadline(item)),
      "area: " + JSON.stringify(item.area),
      "source: " + JSON.stringify(item.source_name),
      "url: " + JSON.stringify(item.url),
      "date: " + JSON.stringify(item.issue_date || new Date().toISOString().slice(0, 10)),
      "authors: " + authorsStr,
      "tags: [" + tags.map(function (t) { return '"' + t + '"'; }).join(", ") + "]",
      "summary: " + JSON.stringify(isExtractive(item) ? "extractive" : "llm"),
      shownScores(item).final !== null ? "score: " + shownScores(item).final.toFixed(1) : null,
      item.metrics && item.metrics.citation_count ? "citations: " + item.metrics.citation_count : null,
      d.author_institutions && d.author_institutions.length ? "institutions: " + JSON.stringify(d.author_institutions) : null,
      "---",
      "",
      "# " + itemHeadline(item),
      "",
      cardSummary(item) ? "> " + cardSummary(item) : null,
      techSummary(item) ? ">\n> **" + tr().techLbl + ":** " + techSummary(item) : null,
      "",
      "- **" + (state.lang === "tr" ? "Kaynak" : "Source") + ":** [" + item.source_name + "](" + item.url + ")",
      links.pdf_url ? "- **PDF:** [" + links.pdf_url + "](" + links.pdf_url + ")" : null,
      links.code_url ? "- **" + (state.lang === "tr" ? "Kod" : "Code") + ":** [" + links.code_url + "](" + links.code_url + ")" : null,
      "",
    ];
    if (!isExtractive(item)) {
      [["sec1", "problem_context"], ["sec2", "method_architecture"], ["sec3", "findings_tradeoffs"]].forEach(function (sec) {
        var text = stripBoilerplate(itemDetailField(item, sec[1]));
        if (text) lines.push("## " + tr()[sec[0]], text, "");
      });
    }
    if (d.abstract_excerpt) {
      lines.push("## " + (state.lang === "tr" ? "Özet Parçası (Abstract)" : "Abstract Excerpt"));
      lines.push("> " + d.abstract_excerpt);
      lines.push("");
    }
    if (d.bibtex) {
      lines.push("## BibTeX");
      lines.push("```bibtex\n" + d.bibtex + "\n```");
      lines.push("");
    }
    return lines.filter(function (l) { return l !== null; }).join("\n");
  }

  function downloadFile(filename, text, mime) {
    var blob = new Blob([text], { type: mime || "text/plain;charset=utf-8" });
    var url = URL.createObjectURL(blob);
    var a = document.createElement("a");
    a.href = url;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
  }

  function jumpRandom() {
    if (!state.issue || !state.issue.items || !state.issue.items.length) return;
    var items = state.issue.items;
    var pick = items[Math.floor(Math.random() * items.length)];
    state.activeItemId = pick.id;
    state.comparing = false;
    navigate(false);
  }


  // --- 5-Minute Daily Audio Briefing (SpeechSynthesis) ---
  var audioState = {
    supported: ("speechSynthesis" in window) && ("SpeechSynthesisUtterance" in window),
    speaking: false,
    paused: false,
    index: 0,
    items: [],
    rate: 1.0,
    utter: null
  };

  function initAudioBrief() {
    if (!audioState.supported || !state.issue || !state.issue.items) return;
    var picks = [];
    AREAS.forEach(function (a) {
      var item = state.issue.items.find(function (i) { return i.area === a.slug && i.is_top_pick; }) ||
                 state.issue.items.find(function (i) { return i.area === a.slug; });
      if (item) picks.push(item);
    });
    audioState.items = picks;
    audioState.index = 0;
  }

  function getSpeechVoice(lang) {
    if (!window.speechSynthesis) return null;
    var voices = window.speechSynthesis.getVoices() || [];
    var prefix = lang === "tr" ? "tr" : "en";
    var found = voices.find(function (v) { return v.lang && v.lang.toLowerCase().indexOf(prefix) === 0; });
    return found || null;
  }

  function speakCurrentItem() {
    if (!audioState.supported || !audioState.items.length) return;
    window.speechSynthesis.cancel();
    if (audioState.index >= audioState.items.length) {
      stopAudioBrief();
      return;
    }
    var item = audioState.items[audioState.index];
    var aMeta = getArea(item.area);
    var head = itemHeadline(item);
    var sum = cardSummary(item);
    var voice = foreignLang(item, state.lang) || state.lang;

    var text = (state.lang === "tr")
      ? (aMeta.numeral + ". Kategori: " + areaTitle(aMeta) + ". " + head + ". " + sum)
      : ("Category " + aMeta.numeral + ": " + areaTitle(aMeta) + ". " + head + ". " + sum);

    var utter = new SpeechSynthesisUtterance(text);
    utter.rate = audioState.rate;
    utter.voice = getSpeechVoice(voice);
    utter.lang = voice === "tr" ? "tr-TR" : "en-US";

    utter.onend = function () {
      if (audioState.speaking && !audioState.paused) {
        audioState.index += 1;
        speakCurrentItem();
      }
    };
    utter.onerror = function () {
      stopAudioBrief();
    };

    audioState.utter = utter;
    audioState.speaking = true;
    audioState.paused = false;
    updateAudioDockUi();
    window.speechSynthesis.speak(utter);
  }

  function toggleAudioBrief() {
    if (!audioState.supported) {
      announce(state.lang === "tr" ? "Tarayıcınız ses sentezlemeyi desteklemiyor." : "Speech synthesis is not supported in this browser.");
      return;
    }
    if (!audioState.speaking) {
      initAudioBrief();
      if (!audioState.items.length) return;
      audioState.index = 0;
      audioState.speaking = true;
      speakCurrentItem();
    } else if (audioState.paused) {
      window.speechSynthesis.resume();
      audioState.paused = false;
      updateAudioDockUi();
    } else {
      window.speechSynthesis.pause();
      audioState.paused = true;
      updateAudioDockUi();
    }
  }

  function stopAudioBrief() {
    if (window.speechSynthesis) window.speechSynthesis.cancel();
    audioState.speaking = false;
    audioState.paused = false;
    audioState.index = 0;
    updateAudioDockUi();
  }

  function nextAudioItem() {
    if (audioState.index < audioState.items.length - 1) {
      audioState.index += 1;
      speakCurrentItem();
    } else {
      stopAudioBrief();
    }
  }

  function prevAudioItem() {
    if (audioState.index > 0) {
      audioState.index -= 1;
      speakCurrentItem();
    }
  }

  function cycleAudioRate() {
    var rates = [1.0, 1.25, 1.5, 1.75];
    var currIdx = rates.indexOf(audioState.rate);
    audioState.rate = rates[(currIdx + 1) % rates.length];
    if (audioState.speaking && !audioState.paused) {
      speakCurrentItem();
    } else {
      updateAudioDockUi();
    }
  }

  function updateAudioDockUi() {
    var dock = document.getElementById("audio-dock");
    var btn = document.getElementById("audiobtn");
    var adToggle = document.getElementById("ad-toggle");
    var adTitle = document.getElementById("ad-title");
    var adMeta = document.getElementById("ad-meta");
    var adRate = document.getElementById("ad-rate");
    var t = tr();

    if (!dock) return;

    if (!audioState.speaking) {
      dock.hidden = true;
      if (btn) btn.textContent = t.audioBriefBtn;
      return;
    }

    dock.hidden = false;
    if (btn) btn.textContent = audioState.paused ? t.audioPaused : t.audioPlaying;
    if (adToggle) adToggle.textContent = audioState.paused ? "▶" : "❚❚";
    if (adRate) adRate.textContent = audioState.rate.toFixed(2).replace(/\.00$/, "") + "×";

    var currItem = audioState.items[audioState.index];
    if (currItem) {
      if (adTitle) adTitle.textContent = itemHeadline(currItem);
      if (adMeta) adMeta.textContent = (audioState.index + 1) + " / " + audioState.items.length;
    }
  }

  // --- Global Events ---
  function resetToHome() {
    state.notice = null;
    state.activeItemId = null;
    state.comparing = false;
    state.showAllList = false;
    state.area = null;
    state.tag = null;
    state.query = "";
    state.savedOnly = false;
    state.sharedShelfIds = [];
    state.filters = { code: false, papers: false, discussed: false };
    var qIn = document.getElementById("q");
    if (qIn) qIn.value = "";
  }

  function focusMain() {
    var mainEl = document.getElementById("list");
    if (mainEl) mainEl.focus({ preventScroll: true });
  }

  function navigate(replace) {
    state.notice = null;
    pushUrl(!!replace);
    renderAll();
    scrollTopNow();
    focusMain();
  }

  function toggleSaved(id) {
    if (state.savedMap[id]) {
      delete state.savedMap[id];
    } else if (state.issue && state.issue.items) {
      var found = state.issue.items.find(function (i) { return i.id === id; });
      if (found) state.savedMap[id] = found;
    }
    saveJson(STORAGE_KEYS.saved, state.savedMap);
    announce(state.savedMap[id] ? tr().savedAnn : tr().unsavedAnn);
  }

  // Saved items may have been stored from a lite payload; upgrade to full where possible.
  function exportList(fallbackFilter) {
    var ids = Object.keys(state.savedMap);
    return ensureFull(false).then(function () {
      return Promise.all(ensureForeignDetail(ids.map(itemById).filter(Boolean), true));
    }).then(function () {
      var items = (state.issue && state.issue.items) || [];
      var list = ids.map(itemById).filter(Boolean);
      if (!list.length) list = items.filter(fallbackFilter);
      return list;
    });
  }

  function rerenderKeepingFocus(selector) {
    renderAll();
    if (selector) {
      var el = document.querySelector(selector);
      if (el) el.focus({ preventScroll: true });
    }
  }

  function bindEvents() {
    var qIn = document.getElementById("q");
    var searchTimer = null;
    if (qIn) {
      qIn.addEventListener("input", function () {
        clearTimeout(searchTimer);
        searchTimer = setTimeout(function () {
          state.query = qIn.value;
          state.notice = null;
          state.activeItemId = null;
          state.comparing = false;
          state.savedOnly = false;
          state.sharedShelfIds = [];
          pushUrl(true);
          renderAll();
        }, 90);
      });
      qIn.addEventListener("keydown", function (e) {
        if (e.key === "Enter") {
          e.preventDefault();
          var first = document.querySelector("#list .rec a.name");
          if (first && state.query.trim()) first.focus();
        }
      });
    }

    var savedBtn = document.getElementById("savedb");
    if (savedBtn) {
      savedBtn.onclick = function () {
        state.savedOnly = !state.savedOnly;
        state.notice = null;
        state.sharedShelfIds = [];
        state.activeItemId = null;
        state.comparing = false;
        pushUrl(false);
        renderAll();
      };
    }

    // Small screens fold the tools into one menu (style.css shows the button below 720 px).
    var moreBtn = document.getElementById("morebtn");
    var more = document.getElementById("more");
    function setMore(open, refocus) {
      more.classList.toggle("open", open);
      moreBtn.setAttribute("aria-expanded", open ? "true" : "false");
      if (!open && refocus) moreBtn.focus();
    }
    if (moreBtn && more) {
      moreBtn.onclick = function () { setMore(!more.classList.contains("open")); };
      document.addEventListener("click", function (e) {
        if (more.classList.contains("open") && !moreBtn.contains(e.target)) setMore(false);
      });
      document.getElementById("acts").addEventListener("keydown", function (e) {
        if (e.key === "Escape" && more.classList.contains("open")) {
          e.stopPropagation();
          setMore(false, true);
        }
      });
    }

    var subBtn = document.getElementById("subbtn");
    if (subBtn) subBtn.onclick = openSubDialog;
    var randBtn = document.getElementById("rand");
    if (randBtn) randBtn.onclick = jumpRandom;
    var kbBtn = document.getElementById("kbbtn");
    if (kbBtn) kbBtn.onclick = openKbHelp;

    var langBtn = document.getElementById("langbtn");
    if (langBtn) {
      langBtn.onclick = function () {
        switchLanguage(state.lang === "en" ? "tr" : "en");
      };
    }

    var trayGo = document.getElementById("tray-go");
    var trayClear = document.getElementById("tray-clear");
    if (trayGo) {
      trayGo.onclick = function (e) {
        e.preventDefault();
        state.comparing = true;
        state.activeItemId = null;
        navigate(false);
      };
    }
    if (trayClear) {
      trayClear.onclick = function () {
        state.cmpIds = [];
        state.comparing = false;
        pushUrl(true);
        renderAll();
        focusMain();
      };
    }

    var fClose = document.getElementById("f-close");
    var fClear = document.getElementById("f-clear");
    var filtDlg = document.getElementById("filt");
    if (fClose && filtDlg) fClose.onclick = function () { filtDlg.close(); };
    if (fClear && filtDlg) {
      fClear.onclick = function () {
        state.tag = null;
        state.filters = { code: false, papers: false, discussed: false };
        filtDlg.close();
        pushUrl(false);
        renderAll();
      };
    }

    var sClose = document.getElementById("s-close");
    var subDlg = document.getElementById("sub");
    if (sClose && subDlg) sClose.onclick = function () { subDlg.close(); };

    var kbhClose = document.getElementById("kbh-close");
    var kbhDlg = document.getElementById("kbh");
    if (kbhClose && kbhDlg) kbhClose.onclick = function () { kbhDlg.close(); };

    var palDlg = document.getElementById("pal");
    var palIn = document.getElementById("pal-q");
    if (palIn) {
      palIn.addEventListener("input", function () {
        renderPaletteList(palIn.value);
      });
      palIn.addEventListener("keydown", function (e) {
        if (e.key === "ArrowDown") {
          e.preventDefault();
          movePalette(1);
        } else if (e.key === "ArrowUp") {
          e.preventDefault();
          movePalette(-1);
        } else if (e.key === "Enter") {
          var sel = document.querySelector('#pal-list [aria-selected="true"]');
          if (sel) {
            e.preventDefault();
            sel.click();
          }
        }
      });
    }

    // Exports (always use the full payload so Layer-2 detail and BibTeX are included)
    var expMd = document.getElementById("exp-md");
    if (expMd) {
      expMd.onclick = function () {
        exportList(function (i) { return i.is_top_pick; }).then(function (list) {
          var md = "# Ahbar Dispatches\n\n" + list.map(formatMarkdown).join("\n---\n\n");
          downloadFile("ahbar-dispatches.md", md, "text/markdown;charset=utf-8");
        });
      };
    }
    var expBib = document.getElementById("exp-bib");
    if (expBib) {
      expBib.onclick = function () {
        exportList(function (i) { return i.is_paper; }).then(function (list) {
          var bib = list.map(function (i) { return i.detail && i.detail.bibtex; }).filter(Boolean).join("\n\n");
          downloadFile("ahbar-citations.bib", bib || "% No BibTeX entries\n", "application/x-bibtex;charset=utf-8");
        });
      };
    }
    var expJson = document.getElementById("exp-json");
    if (expJson) {
      expJson.onclick = function () {
        exportList(function () { return true; }).then(function (list) {
          var clean = list.map(function (i) {
            var c = {};
            Object.keys(i).forEach(function (k) { if (k.charAt(0) !== "_") c[k] = i[k]; });
            if (isExtractive(i) && i.metrics) {
              c.metrics = Object.assign({}, i.metrics);
              delete c.metrics.llm_novelty;
              delete c.metrics.llm_rigor;
              delete c.metrics.final_score;
            }
            return c;
          });
          downloadFile("ahbar-dispatches.json", JSON.stringify(clean, null, 2), "application/json;charset=utf-8");
        });
      };
    }

    // Subscription form, shown only when a service is configured (see openSubDialog). The worker
    // answers what it did: confirmation mail sent, already subscribed, or preferences saved.
    var subForm = document.getElementById("sub-form");
    if (subForm) {
      var isSubmitting = false;
      subForm.addEventListener("submit", function (e) {
        e.preventDefault();
        if (isSubmitting) return;
        var t = tr();
        var msgEl = document.getElementById("sub-msg");
        var emailEl = document.getElementById("sub-email");
        var emailRaw = (emailEl.value || "").trim().toLowerCase();
        var hp = document.getElementById("sub-website");
        if (!isEmail(emailRaw)) {
          if (msgEl) msgEl.textContent = t.subInvalid;
          emailEl.setAttribute("aria-invalid", "true");
          emailEl.focus();
          return;
        }
        emailEl.removeAttribute("aria-invalid");
        if (hp && hp.value) return; // honeypot filled: silently drop (bot)

        state.subPrefs.email = emailRaw;
        state.subPrefs.density = document.getElementById("sub-density").value;
        state.subPrefs.mode = document.getElementById("sub-mode").value;
        state.subPrefs.frequency = document.getElementById("sub-freq").value;
        state.subPrefs.lang = document.getElementById("sub-lang").value;
        state.subPrefs.content_filter = document.getElementById("sub-cfilter").value;
        delete state.subPrefs.token; // older versions stored it
        saveJson(STORAGE_KEYS.prefs, state.subPrefs);

        var submitBtn = subForm.querySelector('button[type="submit"]');
        if (submitBtn) submitBtn.disabled = true;
        isSubmitting = true;

        var gFormUrl = CONFIG.gformUrl;
        var gEmailField = CONFIG.gformEmail || "entry.email";
        var gLangField = CONFIG.gformLang || "entry.lang";

        if (gFormUrl) {
          try {
            var iframeName = "gform_hidden_sink";
            var sink = document.getElementById(iframeName);
            if (!sink) {
              sink = document.createElement("iframe");
              sink.name = iframeName;
              sink.id = iframeName;
              sink.hidden = true;
              sink.setAttribute("aria-hidden", "true");
              document.body.appendChild(sink);
            }
            var tempForm = document.createElement("form");
            tempForm.action = gFormUrl;
            tempForm.method = "POST";
            tempForm.target = iframeName;
            tempForm.hidden = true;
            var emInput = document.createElement("input");
            emInput.name = gEmailField;
            emInput.value = emailRaw;
            tempForm.appendChild(emInput);
            if (gLangField && state.subPrefs.lang) {
              var langInput = document.createElement("input");
              langInput.name = gLangField;
              langInput.value = state.subPrefs.lang;
              tempForm.appendChild(langInput);
            }
            document.body.appendChild(tempForm);
            tempForm.submit();
            setTimeout(function () { tempForm.remove(); }, 1500);
          } catch (err) {}
        }

        var payload = Object.assign({}, state.subPrefs, { website: hp ? hp.value : "" });
        if (state.subToken) payload.token = state.subToken; // signed link: update without re-confirming

        // The form sink cannot be read back, so that path never claims success.
        var req = CONFIG.apiUrl
          ? postApi("/api/subscribe", { "Content-Type": "application/json" }, JSON.stringify(payload)).then(function (r) {
              if (!r.ok) return "subFail";
              if (r.body.verified) return "subSaved";
              if (r.body.requires_magic_link) return "subKnown";
              return r.body.confirmation_sent === false ? "subPending" : "subSent";
            })
          : Promise.resolve("subForwarded");

        req.then(function (status) {
          if (msgEl) msgEl.textContent = t[status];
        }).finally(function () {
          setTimeout(function () {
            isSubmitting = false;
            if (submitBtn) submitBtn.disabled = false;
          }, 800);
        });
      });
    }

    // Delegated clicks
    document.addEventListener("click", function (e) {
      if (e.defaultPrevented) return;
      var modified = e.ctrlKey || e.metaKey || e.shiftKey || e.button === 1;

      var latestLink = e.target.closest("[data-latest]");
      if (latestLink && !modified) {
        e.preventDefault();
        resetToHome();
        if (currentIssueDate()) loadIssueDate(latestDate());
        else pushUrl(false), renderAll();
        scrollTopNow();
        focusMain();
        return;
      }

      if (e.target.closest("[data-retry]")) {
        openRoute();
        return;
      }

      var homeLink = e.target.closest("[data-home]");
      if (homeLink) {
        if (modified && homeLink.tagName === "A") return;
        e.preventDefault();
        resetToHome();
        navigate(false);
        return;
      }

      var clearSearch = e.target.closest("[data-clear-search]");
      if (clearSearch) {
        state.query = "";
        if (qIn) {
          qIn.value = "";
          qIn.focus();
        }
        pushUrl(false);
        renderAll();
        return;
      }

      var allLink = e.target.closest("[data-all]");
      if (allLink && !modified) {
        e.preventDefault();
        state.showAllList = true;
        state.area = null;
        state.tag = null;
        state.query = "";
        if (qIn) qIn.value = "";
        state.activeItemId = null;
        state.comparing = false;
        state.savedOnly = false;
        navigate(false);
        return;
      }

      var areaLink = e.target.closest("[data-area]");
      if (areaLink && !modified) {
        e.preventDefault();
        state.area = areaLink.getAttribute("data-area");
        state.tag = null;
        state.activeItemId = null;
        state.comparing = false;
        state.showAllList = false;
        state.savedOnly = false;
        state.sharedShelfIds = [];
        navigate(false);
        return;
      }

      var itemLink = e.target.closest("[data-item]");
      if (itemLink && !modified) {
        e.preventDefault();
        state.activeItemId = itemLink.getAttribute("data-item");
        state.comparing = false;
        var palD = document.getElementById("pal");
        if (palD && palD.open) palD.close();
        navigate(false);
        return;
      }

      var cmpBtn = e.target.closest("[data-cmp]");
      if (cmpBtn) {
        var cid = cmpBtn.getAttribute("data-cmp");
        var cidx = state.cmpIds.indexOf(cid);
        if (cidx >= 0) {
          state.cmpIds.splice(cidx, 1);
        } else {
          if (state.cmpIds.length >= 3) state.cmpIds.shift();
          state.cmpIds.push(cid);
        }
        announce(tr().cmpGo(state.cmpIds.length));
        rerenderKeepingFocus('[data-cmp="' + cssEsc(cid) + '"]');
        return;
      }

      var cmpRem = e.target.closest("[data-cmp-remove]");
      if (cmpRem) {
        var rid = cmpRem.getAttribute("data-cmp-remove");
        state.cmpIds = state.cmpIds.filter(function (x) { return x !== rid; });
        if (state.cmpIds.length === 0) state.comparing = false;
        pushUrl(true);
        renderAll();
        focusMain();
        return;
      }

      var qChip = e.target.closest("[data-q]");
      if (qChip && !modified) {
        e.preventDefault();
        state.query = qChip.getAttribute("data-q");
        if (qIn) qIn.value = state.query;
        state.activeItemId = null;
        state.comparing = false;
        state.savedOnly = false;
        navigate(false);
        return;
      }

      var tagBtn = e.target.closest("[data-tag]");
      if (tagBtn) {
        var tg = tagBtn.getAttribute("data-tag");
        state.tag = state.tag === tg ? null : tg;
        state.activeItemId = null;
        state.comparing = false;
        state.savedOnly = false;
        navigate(false);
        return;
      }

      var dlgTag = e.target.closest("[data-dlg-tag]");
      if (dlgTag) {
        var dtg = dlgTag.getAttribute("data-dlg-tag");
        state.tag = state.tag === dtg ? null : dtg;
        if (filtDlg) filtDlg.close();
        pushUrl(false);
        renderAll();
        return;
      }

      var clearTag = e.target.closest("[data-clear-tag]");
      if (clearTag) {
        state.tag = null;
        pushUrl(false);
        renderAll();
        focusMain();
        return;
      }

      var toggleFilter = e.target.closest("[data-toggle-filter]");
      if (toggleFilter) {
        var fk = toggleFilter.getAttribute("data-toggle-filter");
        state.filters[fk] = !state.filters[fk];
        rerenderKeepingFocus('[data-toggle-filter="' + fk + '"]');
        return;
      }

      var saveBtnEl = e.target.closest("[data-save]");
      if (saveBtnEl) {
        var sid = saveBtnEl.getAttribute("data-save");
        toggleSaved(sid);
        rerenderKeepingFocus('[data-save="' + cssEsc(sid) + '"]');
        return;
      }

      var subAreaBtn = e.target.closest("[data-sub-area]");
      if (subAreaBtn) {
        var sa = subAreaBtn.getAttribute("data-sub-area");
        state.subPrefs.areas = state.subPrefs.areas || [];
        var idx = state.subPrefs.areas.indexOf(sa);
        if (idx >= 0) state.subPrefs.areas.splice(idx, 1);
        else state.subPrefs.areas.push(sa);
        renderSubPickers();
        var again = document.querySelector('[data-sub-area="' + cssEsc(sa) + '"]');
        if (again) again.focus();
        return;
      }

      var subTagBtn = e.target.closest("[data-sub-tag]");
      if (subTagBtn) {
        var st = subTagBtn.getAttribute("data-sub-tag");
        state.subPrefs.tags = state.subPrefs.tags || [];
        var tidx = state.subPrefs.tags.indexOf(st);
        if (tidx >= 0) state.subPrefs.tags.splice(tidx, 1);
        else state.subPrefs.tags.push(st);
        renderSubPickers();
        var again2 = document.querySelector('[data-sub-tag="' + cssEsc(st) + '"]');
        if (again2) again2.focus();
        return;
      }

      var palArea = e.target.closest("[data-pal-area]");
      if (palArea) {
        state.area = palArea.getAttribute("data-pal-area");
        state.activeItemId = null;
        state.comparing = false;
        state.showAllList = false;
        state.savedOnly = false;
        if (palDlg) palDlg.close();
        navigate(false);
        return;
      }

      var palItem = e.target.closest("[data-pal-item]");
      if (palItem) {
        state.activeItemId = palItem.getAttribute("data-pal-item");
        state.comparing = false;
        if (palDlg) palDlg.close();
        navigate(false);
        return;
      }
    });

    var topBtn = document.getElementById("top");
    if (topBtn) {
      var ticking = false;
      window.addEventListener("scroll", function () {
        if (ticking) return;
        ticking = true;
        requestAnimationFrame(function () {
          topBtn.classList.toggle("show", window.scrollY > 600);
          ticking = false;
        });
      }, { passive: true });
      topBtn.onclick = function () {
        scrollTopNow();
        var skip = document.getElementById("logo");
        if (skip) skip.focus({ preventScroll: true });
      };
    }

    window.addEventListener("popstate", function () {
      if (window.location.search === lastSearch) return; // only the #fragment changed
      lastSearch = window.location.search;
      openRoute();
    });

    // Keyboard shortcuts: / search · ? help · Ctrl/⌘K palette · j/k move · Enter open ·
    // o source · s save · c compare · r random · Esc clear/close
    document.addEventListener("keydown", function (e) {
      if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key && e.key.toLowerCase() === "k") {
        e.preventDefault();
        openCommandPalette();
        return;
      }
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      if (document.querySelector("dialog[open]")) return;

      var ae = document.activeElement;
      var tag = ae ? ae.tagName : "";
      var inInput = tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || (ae && ae.isContentEditable);

      if (e.key === "Escape") {
        if (inInput && ae) {
          if (ae.id === "q" && ae.value) {
            ae.value = "";
            state.query = "";
            pushUrl(true);
            renderAll();
          } else {
            ae.blur();
          }
          return;
        }
        if (!isAtHome() || state.cmpIds.length) {
          resetToHome();
          navigate(false);
        }
        return;
      }

      if (inInput) return;

      if (e.key === "/") {
        e.preventDefault();
        if (qIn) {
          qIn.focus();
          qIn.select();
        }
      } else if (e.key === "?") {
        e.preventDefault();
        openKbHelp();
      } else if (e.key === "r") {
        e.preventDefault();
        jumpRandom();
      } else if (!state.activeItemId && !state.comparing && state.visibleItems.length > 0) {
        var len = state.visibleItems.length;
        var cur = state.kbIndex >= 0 && state.kbIndex < len ? state.visibleItems[state.kbIndex] : null;
        if (e.key === "j") {
          e.preventDefault();
          state.kbIndex = Math.min(len - 1, state.kbIndex + 1);
          highlightKb();
        } else if (e.key === "k") {
          e.preventDefault();
          state.kbIndex = Math.max(0, state.kbIndex - 1);
          highlightKb();
        } else if (e.key === "Enter" && cur && !(ae && /^(A|BUTTON)$/.test(ae.tagName) && !ae.closest(".kb-focus"))) {
          e.preventDefault();
          state.activeItemId = cur.id;
          navigate(false);
        } else if (e.key === "o" && cur) {
          e.preventDefault();
          var targetUrl = safeUrl(cur.url);
          if (targetUrl !== "#") window.open(targetUrl, "_blank", "noopener");
        } else if (e.key === "s" && cur) {
          e.preventDefault();
          var keep = state.kbIndex;
          toggleSaved(cur.id);
          renderAll();
          state.kbIndex = keep;
          highlightKb();
        } else if (e.key === "c" && cur) {
          e.preventDefault();
          var keep2 = state.kbIndex;
          var ci = state.cmpIds.indexOf(cur.id);
          if (ci >= 0) state.cmpIds.splice(ci, 1);
          else {
            if (state.cmpIds.length >= 3) state.cmpIds.shift();
            state.cmpIds.push(cur.id);
          }
          announce(tr().cmpGo(state.cmpIds.length));
          renderAll();
          state.kbIndex = keep2;
          highlightKb();
        }
      }
    });
  }

  function cssEsc(s) {
    return window.CSS && CSS.escape ? CSS.escape(s) : String(s).replace(/["\\]/g, "\\$&");
  }

  function highlightKb() {
    var prev = document.querySelectorAll("#list .rec.kb-focus");
    for (var i = 0; i < prev.length; i++) prev[i].classList.remove("kb-focus");
    var item = state.visibleItems[state.kbIndex];
    if (!item) return;
    var el = document.querySelector('#list .rec[data-item-id="' + cssEsc(item.id) + '"]');
    if (!el) return;
    el.classList.add("kb-focus");
    var link = el.querySelector("a.name");
    if (link) link.focus({ preventScroll: true });
    el.scrollIntoView({ block: "nearest", behavior: prefersReducedMotion() ? "auto" : "smooth" });
  }

  initTheme();
  bindEvents();
  openRoute();
})();
