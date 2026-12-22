import test from "node:test";
import assert from "node:assert/strict";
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
