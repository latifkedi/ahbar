import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import { createRequire } from "node:module";

const ui = createRequire(import.meta.url)("../app.js");
const want = (qs) => ui.requestedIssue(new URLSearchParams(qs));

test("validIssueDate accepts only real calendar dates in exact YYYY-MM-DD form", () => {
  assert.equal(ui.validIssueDate("2026-10-25"), "2026-10-25");
  assert.equal(ui.validIssueDate("2028-02-29"), "2028-02-29");
  for (const bad of [
    "", null, undefined, 20261025, "../../x", "2026-10-25/../x", "2026-10-25.json", " 2026-10-25",
    "2026-10-25\n", "2026-1-5", "2026-13-01", "2026-02-30", "2027-02-29", "0000-00-00", "２０２６-10-25"
  ]) {
    assert.equal(ui.validIssueDate(bad), null, JSON.stringify(bad));
  }
});

test("?item= alone resolves to the issue named by its id (old e-mail and feed links)", () => {
  assert.deepEqual(want("?item=2026-12-17-04-some-slug"), { date: "2026-12-17", invalid: false });
  assert.deepEqual(want("?lang=tr&item=2026-10-25-01-show-hn"), { date: "2026-10-25", invalid: false });
  for (const id of ["hello", "2026-12-17", "2026-12-17x04", "2026-02-31-01-x", "../../etc/passwd"]) {
    assert.deepEqual(want("?item=" + encodeURIComponent(id)), { date: null, invalid: false }, id);
  }
});

test("?issue= wins over the item id and is reported when malformed", () => {
  assert.deepEqual(want("?issue=2026-10-25&item=2026-12-17-04-x"), { date: "2026-10-25", invalid: false });
  assert.deepEqual(want("?issue=../../x"), { date: null, invalid: true });
  assert.deepEqual(want("?issue=2026-02-31&item=2026-12-17-04-x"), { date: null, invalid: true });
  assert.deepEqual(want("?issue="), { date: null, invalid: false });
  assert.deepEqual(want(""), { date: null, invalid: false });
});

test("both languages define the same interface strings", () => {
  const shape = (v) =>
    v && typeof v === "object" && !Array.isArray(v)
      ? Object.fromEntries(Object.keys(v).sort().map((k) => [k, shape(v[k])]))
      : typeof v;
  assert.deepEqual(shape(ui.T.tr), shape(ui.T.en));
});

test("unsubscribing is only offered with a configured service and a well-formed signed link", () => {
  const token = "0123456789abcdef0123456789abcdef";
  assert.equal(ui.unsubState("", "a@example.org", token), "off");
  assert.equal(ui.unsubState("https://api.example.org", "a@example.org", token), "ask");
  assert.equal(ui.unsubState("https://api.example.org", "a@example.org", "x"), "invalid");
  assert.equal(ui.unsubState("https://api.example.org", "", token), "invalid");
  assert.match(ui.T.tr.unsub.off("a@example.org"), /hiçbir şey değişmedi/);
  assert.doesNotMatch(ui.T.tr.unsub.off("a@example.org"), /çıkarıldı/);
  // The engine sets no Reply-To, so a reply is not a way out it can promise.
  assert.doesNotMatch(ui.T.tr.unsub.off("") + ui.T.en.unsub.off(""), /yanıtla|reply/);
});

test("apiBaseFrom accepts https or the page's own origin only", () => {
  const origin = "http://127.0.0.1:8080";
  assert.equal(ui.apiBaseFrom("https://api.example.org/", origin), "https://api.example.org");
  assert.equal(ui.apiBaseFrom("https://api.example.org/v1/?x=1#y", origin), "https://api.example.org/v1");
  assert.equal(ui.apiBaseFrom("http://127.0.0.1:8080", origin), origin);
  for (const bad of ["", null, "http://api.example.org", "javascript:alert(1)", "api.example.org"]) {
    assert.equal(ui.apiBaseFrom(bad, origin), "", String(bad));
  }
});

test("scores are shown only for records a language model actually read", () => {
  const metrics = { final_score: 13.17, llm_novelty: 7.8, llm_rigor: 8.2 };
  const none = { final: null, novelty: null, rigor: null };
  assert.deepEqual(ui.shownScores({ summary_quality: "extractive", metrics }), none);
  assert.deepEqual(ui.shownScores({ metrics }), none, "issues before summary_quality existed");
  assert.deepEqual(ui.shownScores({ summary_quality: "llm", metrics }), { final: 13.17, novelty: 7.8, rigor: 8.2 });
  assert.deepEqual(ui.shownScores({ summary_quality: "llm", metrics: { final_score: 9 } }), { final: 9, novelty: null, rigor: null });
  assert.deepEqual(ui.shownScores({ summary_quality: "llm", metrics: { final_score: "<b>9</b>" } }), none);
  assert.deepEqual(ui.shownScores({ summary_quality: "llm" }), none);
});

test("committed issues never expose the engine's placeholder scores", () => {
  const dir = new URL("../data/issues/", import.meta.url);
  for (const name of ["2026-10-25.json", "2026-12-21.json"]) {
    const issue = JSON.parse(fs.readFileSync(new URL(name, dir), "utf8"));
    for (const item of issue.items) assert.equal(ui.shownScores(item).rigor, null, item.id);
  }
});

test("quality line and language label depend on fields the engine really sent", () => {
  assert.deepEqual(ui.qualityCounts({ llm_count: 0, tr_count: 90 }, 90), { llm: 0, tr: 90 });
  assert.deepEqual(ui.qualityCounts({ sources_checked: 102 }, 90), { llm: null, tr: null });
  assert.deepEqual(ui.qualityCounts(undefined, 90), { llm: null, tr: null });
  assert.deepEqual(ui.qualityCounts({ llm_count: 91, tr_count: "<b>" }, 90), { llm: null, tr: null });

  assert.equal(ui.foreignLang({ content_lang: "en" }, "tr"), "en");
  assert.equal(ui.foreignLang({ content_lang: "tr" }, "tr"), "");
  assert.equal(ui.foreignLang({}, "tr"), "");
  assert.equal(ui.foreignLang({ content_lang: "en" }, "en"), "");
});

test("mechanical summaries of early issues count as no summary", () => {
  assert.equal(ui.stripBoilerplate("X aracılığıyla yayınlandı. Bağlantılı kaynakta birincil tartışma ve teknik özellikler mevcuttur."), "");
  assert.equal(ui.stripBoilerplate("  A real sentence. "), "A real sentence.");
  assert.equal(ui.stripBoilerplate(null), "");
});

test("formulas put every character in a MathML token element", () => {
  const m = ui.latexToMathml;
  assert.equal(m("1/15"), "<mrow><mn>1</mn><mo>/</mo><mn>15</mn></mrow>");
  assert.equal(m("x_i^2"), "<mrow><msubsup><mi>x</mi><mrow><mi>i</mi></mrow><mrow><mn>2</mn></mrow></msubsup></mrow>");
  assert.equal(m("\\frac{n}{4}"), "<mrow><mfrac><mrow><mi>n</mi></mrow><mrow><mn>4</mn></mrow></mfrac></mrow>");
  assert.match(m("\\mathbb{R}"), /<mi>ℝ<\/mi>/);
  assert.match(m("O(\\log n)"), /<mtext>log\u2009<\/mtext><mi>n<\/mi>/);
  assert.match(m("<img src=x>"), /^<mrow><mo>&lt;<\/mo>/);
  assert.doesNotMatch(m("\\text{<img src=x>}\\constructor"), /<img|function/);
  assert.equal(m("\\text{\\constructor}"), "<mrow><mtext>constructor</mtext></mrow>");
  // mfrac, msup and mover are only valid with all their children.
  assert.equal(m("\\frac{a}\\left"), "<mrow><mfrac><mrow><mi>a</mi></mrow><mrow></mrow></mfrac></mrow>");
  assert.equal(m("\\left^2"), "<mrow><msup><mrow></mrow><mrow><mn>2</mn></mrow></msup></mrow>");

  const dir = new URL("../data/issues/", import.meta.url);
  const files = fs.readdirSync(dir).filter((f) => f.endsWith(".en.json")).slice(-20);
  let count = 0;
  for (const f of files) {
    for (const [, expr] of fs.readFileSync(new URL(f, dir), "utf8").matchAll(/\$([^$"]{1,150})\$/g)) {
      const html = m(expr.replace(/\\\\/g, "\\"));
      const bare = html.replace(/<(mi|mn|mo|mtext)>[^<]*<\/\1>/g, "").replace(/<[^>]+>/g, "");
      assert.equal(bare, "", expr);
      const stack = [];
      for (const [, close, name] of html.matchAll(/<(\/?)([a-z]+)[^>]*>/g)) close ? assert.equal(stack.pop(), name, expr) : stack.push(name);
      assert.equal(stack.length, 0, expr);
      count++;
    }
  }
  assert.ok(count > 200);
});

test("malformed and deeply nested formulas do not throw", () => {
  for (const s of ["", "{", "}", "^", "_", "x^", "\\frac", "\\", "\\frac{a", "a}}b", "{".repeat(150), "^".repeat(150), "\\sqrt".repeat(30),
    "{".repeat(50000), "\\sqrt".repeat(50000), "^".repeat(50000), "\\frac{".repeat(50000), "\\hat".repeat(50000)]) {
    assert.equal(typeof ui.latexToMathml(s), "string");
  }
});

test("formulas are found by all four delimiters; money and lone signs stay text", () => {
  const f = ui.formatMathHtml;
  for (const s of ["at $x$ b", "at \\(x\\) b", "at $$x$$ b", "at \\[x\\] b"]) assert.match(f(s), /^at <math .*<mi>x<\/mi><\/mrow><\/math> b$/, s);
  for (const s of ["Costs $5 million this year.", "A $5-$10 fee, or $5M-$10M in total.", "A lone $ sign", "Torn $x_1 + …", "Open \\(x", "$$", "$$$$", "$$" + "{".repeat(5000) + "$$"]) {
    assert.equal(f(s), s);
  }
  assert.equal(f("\\$5 <b>"), "$5 &lt;b&gt;");
});

test("invented sample records never reach a committed issue, and withdrawn issues say why", () => {
  const seed = fs.readFileSync(new URL("../crates/engine/src/seed.rs", import.meta.url), "utf8");
  const invented = [...seed.matchAll(/^\s+url: "([^"]+)"/gm)].map((m) => m[1]);
  assert.equal(invented.length, 30);
  const dir = new URL("../data/", import.meta.url);
  const files = fs.readdirSync(new URL("issues/", dir)).map((f) => "issues/" + f)
    .concat(fs.readdirSync(dir).filter((f) => f.endsWith(".json")));
  for (const f of files) {
    const text = fs.readFileSync(new URL(f, dir), "utf8");
    for (const url of invented) assert.ok(!text.includes(url), f + " contains " + url);
  }
  for (const date of ["2026-10-19", "2026-10-20"]) {
    for (const lang of ["", ".tr", ".en"]) {
      const issue = JSON.parse(fs.readFileSync(new URL(`issues/${date}${lang}.json`, dir), "utf8"));
      assert.equal(issue.items.length, 0);
      assert.equal(issue.correction.removed, 30);
      assert.ok(issue.correction.note_tr && issue.correction.note_en);
    }
  }
});

test("search filters survive Turkish capitals and a field code means that field only", () => {
  const paper = { area: "physics", is_paper: true, authors: ["İnci Işık"], tags: ["quantum-computing"] };
  const hit = (q, item = paper) => ui.computeItemSearchScore(item, q) > 0;
  for (const q of ["is:paper", "İs:paper", "IS:PAPER", "İS:MAKALE", "ETİKET:quantum-computing", "yazar:IŞIK", "Yazar:inci", "alan:physics", "ALAN:FİZİK"]) {
    assert.ok(hit(q), q);
  }
  assert.ok(hit("is:seçkin", { area: "cs", is_top_pick: true }));
  for (const area of ["physics", "math", "econ"]) assert.ok(!hit("alan:cs", { area }), area);
  assert.ok(hit("alan:cs", { area: "cs" }));
  assert.ok(!hit("is:code"));
});

test("whatever a card prints can be searched for", () => {
  const item = {
    area: "bio", headline: "Başlık", summary: "Uzun özet.", summary_simple: "Işıldayan bakteriler", source_name: "Quanta Magazine",
    detail: { findings_tradeoffs: "Verim yüzde on arttı" }
  };
  for (const q of ["ışıldayan", "IŞILDAYAN", "quanta", "verim", "uzun"]) assert.ok(ui.computeItemSearchScore(item, q) > 0, q);
  assert.equal(ui.computeItemSearchScore(item, "zürafa"), 0);
});

test("formula commands that math.rs draws are drawn on the page too", () => {
  const drawn = ui.latexToMathml("M_\\odot \\le \\lVert x\\rVert \\emph{s} \\textsf{FROST}");
  for (const part of ["⊙", "‖", "<mtext>s</mtext>", "<mtext>FROST</mtext>"]) assert.ok(drawn.includes(part), `${part}: ${drawn}`);
  assert.ok(!drawn.includes("odot") && !drawn.includes("Vert"), drawn);
});
