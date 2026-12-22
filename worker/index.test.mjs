import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import {
  sanitizePreferences,
  hasControlChars,
  isValidEmail,
  constantTimeEqual,
  resolveHmacSecret,
  verifyBearerToken,
  signSubscriberToken,
  signConfirmToken,
  verifyConfirmToken,
  isHoneypotTriggered,
  sanitizeAreas,
  sanitizeTags,
  sanitizeLang,
  escapeHtml,
  escapeXml,
  sanitizeHttpUrl,
  createMemoryRateLimiter,
  parseAuthParamsFromRequest,
  createWorkerHandler
} from "./index.js";

const TEST_SECRET = "prod-grade-test-hmac-secret-2026-xyz";

function createMockD1() {
  const subscribers = new Map();
  const votes = new Map();
  const rateLimits = new Map();

  return {
    subscribers,
    votes,
    rateLimits,
    prepare(sql) {
      let args = [];
      const stmt = {
        bind(...params) {
          args = params;
          return stmt;
        },
        async first() {
          if (sql.includes("FROM subscribers WHERE email")) {
            return subscribers.get(args[0]) ?? null;
          }
          if (sql.includes("FROM rate_limits WHERE key")) {
            return rateLimits.get(args[0]) ?? null;
          }
          return null;
        },
        async all() {
          if (sql.includes("FROM subscribers WHERE verified = 1")) {
            return {
              results: Array.from(subscribers.values()).filter((s) => s.verified === 1)
            };
          }
          if (sql.includes("FROM subscribers WHERE verified = 0")) {
            return {
              results: Array.from(subscribers.values()).filter((s) => s.verified === 0)
            };
          }
          return { results: [] };
        },
        async run() {
          if (sql.startsWith("INSERT INTO subscribers")) {
            const [email, mode, density, frequency, content_filter, areas_json, tags_json, lang = "tr"] = args;
            subscribers.set(email, {
              email,
              mode,
              density,
              frequency,
              content_filter,
              areas_json,
              tags_json,
              lang,
              verified: 0,
              created_at: "2026-11-29T00:00:00Z",
              updated_at: "2026-11-29T00:00:00Z"
            });
          } else if (sql.startsWith("UPDATE subscribers\n") || sql.includes("SET mode = ?2")) {
            const [email, mode, density, frequency, content_filter, areas_json, tags_json, lang = "tr"] = args;
            const cur = subscribers.get(email);
            if (cur) {
              Object.assign(cur, { mode, density, frequency, content_filter, areas_json, tags_json, lang });
            }
          } else if (sql.includes("SET verified = 1")) {
            const cur = subscribers.get(args[0]);
            if (cur) cur.verified = 1;
          } else if (sql.startsWith("DELETE FROM subscribers")) {
            subscribers.delete(args[0]);
          } else if (sql.startsWith("INSERT INTO item_votes")) {
            const [item_id, vote, voter_hash] = args;
            votes.set(`${item_id}|${voter_hash}`, { item_id, vote, voter_hash });
          } else if (sql.startsWith("INSERT INTO rate_limits")) {
            const [key, window_start] = args;
            rateLimits.set(key, { key, count: 1, window_start });
          } else if (sql.startsWith("UPDATE rate_limits")) {
            const cur = rateLimits.get(args[0]);
            if (cur) cur.count += 1;
          }
          return { success: true };
        }
      };
      return stmt;
    }
  };
}

// --- Pure unit tests ---

test("isValidEmail rejects control characters before trim and header injection payloads", () => {
  assert.equal(isValidEmail("alice@example.org"), true);
  assert.equal(isValidEmail("alice+ahbar@sub.example.co.uk"), true);
  assert.equal(isValidEmail("  alice@example.org  "), true);

  // Trailing/embedded CR, LF, NUL, TAB, Unicode line separators
  assert.equal(isValidEmail("alice@example.org\r\n"), false);
  assert.equal(isValidEmail("alice@example.org\n"), false);
  assert.equal(isValidEmail("alice@example.org\r"), false);
  assert.equal(isValidEmail("alice@example.org\r\nBcc: victim@evil.com"), false);
  assert.equal(isValidEmail("alice\0@example.org"), false);
  assert.equal(isValidEmail("\talice@example.org"), false);
  assert.equal(isValidEmail("alice@example.org\u2028"), false);
  assert.equal(isValidEmail("alice@example.org\u2029"), false);

  // Malformed local/domain/XSS payloads
  assert.equal(isValidEmail("a<script>@example.org"), false);
  assert.equal(isValidEmail("a..b@example.org"), false);
  assert.equal(isValidEmail(".alice@example.org"), false);
  assert.equal(isValidEmail("alice@-example.org"), false);
  assert.equal(isValidEmail("alice@example.c"), false);
  assert.equal(isValidEmail("alice@localhost"), false);
  assert.equal(hasControlChars("ok@example.org"), false);
  assert.equal(hasControlChars("bad\x1f@example.org"), true);
});

test("resolveHmacSecret rejects missing, short, and default secrets", () => {
  assert.equal(resolveHmacSecret({}), null);
  assert.equal(resolveHmacSecret({ AHBAR_HMAC_SECRET: "" }), null);
  assert.equal(resolveHmacSecret({ AHBAR_HMAC_SECRET: "   " }), null);
  assert.equal(resolveHmacSecret({ AHBAR_HMAC_SECRET: "short-secret" }), null);
  assert.equal(resolveHmacSecret({ AHBAR_HMAC_SECRET: "ahbar-default-dev-hmac-secret-key" }), null);
  assert.equal(resolveHmacSecret({ AHBAR_HMAC_SECRET: "AHBAR-DEFAULT-DEV-HMAC-SECRET-KEY" }), null);
  assert.equal(resolveHmacSecret({ AHBAR_HMAC_SECRET: `${TEST_SECRET}\n` }), null);
  assert.equal(resolveHmacSecret({ AHBAR_HMAC_SECRET: TEST_SECRET }), TEST_SECRET);
});

test("constantTimeEqual and verifyBearerToken reject substring, prefix, and malformed headers", () => {
  assert.equal(constantTimeEqual("abcdef", "abcdef"), true);
  assert.equal(constantTimeEqual("abcdef", "abcdeg"), false);
  assert.equal(constantTimeEqual("abcdef", "abcde"), false);
  assert.equal(constantTimeEqual("", ""), true);

  assert.equal(verifyBearerToken(`Bearer ${TEST_SECRET}`, TEST_SECRET), true);
  // Substring attacks that previously passed .includes(expectedSecret)
  assert.equal(verifyBearerToken(`Bearer prefix-${TEST_SECRET}-suffix`, TEST_SECRET), false);
  assert.equal(verifyBearerToken(`Basic ${TEST_SECRET}`, TEST_SECRET), false);
  assert.equal(verifyBearerToken(`${TEST_SECRET}`, TEST_SECRET), false);
  assert.equal(verifyBearerToken(`Bearer  ${TEST_SECRET}`, TEST_SECRET), false);
  assert.equal(verifyBearerToken(`Bearer ${TEST_SECRET} extra`, TEST_SECRET), false);
  assert.equal(verifyBearerToken(`Bearer ${TEST_SECRET}\r\n`, TEST_SECRET), false);
  // Default secret must never verify even if header matches it
  assert.equal(
    verifyBearerToken("Bearer ahbar-default-dev-hmac-secret-key", "ahbar-default-dev-hmac-secret-key"),
    false
  );
  assert.equal(verifyBearerToken("Bearer ", ""), false);
});

test("HMAC tokens enforce domain separation and expiry between subscriber and confirm tokens", async () => {
  const now = 1764380000;
  const exp = now + 3600;
  const subToken = await signSubscriberToken("Alice@Example.org", TEST_SECRET);
  const confirmToken = await signConfirmToken("Alice@Example.org", TEST_SECRET, exp);

  assert.equal(subToken.length, 32);
  assert.equal(confirmToken.length, 32);
  assert.notEqual(subToken, confirmToken);

  // Valid confirm token passes before expiry
  assert.deepEqual(await verifyConfirmToken("alice@example.org", confirmToken, exp, TEST_SECRET, now), {
    ok: true,
    reason: "ok"
  });
  // Subscriber magic-link token CANNOT confirm
  assert.equal((await verifyConfirmToken("alice@example.org", subToken, exp, TEST_SECRET, now)).ok, false);
  // Expired confirm token fails
  assert.deepEqual(await verifyConfirmToken("alice@example.org", confirmToken, exp, TEST_SECRET, exp + 1), {
    ok: false,
    reason: "expired"
  });
  // Wrong email fails
  assert.equal((await verifyConfirmToken("bob@example.org", confirmToken, exp, TEST_SECRET, now)).ok, false);
});

test("isHoneypotTriggered, sanitizers, and rate limiter enforce bounds", () => {
  assert.equal(isHoneypotTriggered({ email: "a@b.com" }), false);
  assert.equal(isHoneypotTriggered({ email: "a@b.com", website: "" }), false);
  assert.equal(isHoneypotTriggered({ email: "a@b.com", website: "   " }), false);
  assert.equal(isHoneypotTriggered({ email: "a@b.com", website: "https://spam.invalid" }), true);
  assert.equal(isHoneypotTriggered({ email: "a@b.com", hp: "bot" }), true);
  assert.equal(isHoneypotTriggered({ email: "a@b.com", _gotcha: true }), true);

  assert.deepEqual(sanitizeAreas(["ai", "<script>", "ai", "math"]), ["ai", "math"]);
  assert.deepEqual(sanitizeTags(["rust", "bad tag!", "ml_2026", "rust"]), ["rust", "ml_2026"]);
  assert.equal(escapeHtml(`<a href="x">'&`), "&lt;a href=&quot;x&quot;&gt;&#39;&amp;");
  assert.equal(escapeXml(`a'b"c<d>&`), "a&apos;b&quot;c&lt;d&gt;&amp;");
  assert.equal(sanitizeHttpUrl("javascript:alert(1)", "https://example.org"), "https://example.org");
  assert.equal(sanitizeHttpUrl("https://arxiv.org/abs/2611.00001", "https://example.org"), "https://arxiv.org/abs/2611.00001");

  const limiter = createMemoryRateLimiter({ maxEntries: 2 });
  assert.equal(limiter.check("k1", 2, 60, 100).allowed, true);
  assert.equal(limiter.check("k1", 2, 60, 105).allowed, true);
  const blocked = limiter.check("k1", 2, 60, 110);
  assert.equal(blocked.allowed, false);
  assert.equal(blocked.retryAfterSec, 50);
  // Resets after window passes
  assert.equal(limiter.check("k1", 2, 60, 160).allowed, true);
  // Bounded memory eviction
  limiter.check("k2", 2, 60, 160);
  limiter.check("k3", 2, 60, 160);
  assert.equal(limiter.size(), 2);
});

test("parseAuthParamsFromRequest supports RFC 8058 query, form body, and JSON body", () => {
  const qUrl = new URL("https://api.example.org/api/unsubscribe?email=a%40b.org&token=abcd");
  assert.deepEqual(
    parseAuthParamsFromRequest(qUrl, "application/x-www-form-urlencoded", "List-Unsubscribe=One-Click"),
    { email: "a@b.org", token: "abcd", exp: "" }
  );

  const bareUrl = new URL("https://api.example.org/api/unsubscribe");
  assert.deepEqual(
    parseAuthParamsFromRequest(bareUrl, "application/x-www-form-urlencoded", "email=a%40b.org&token=ef01"),
    { email: "a@b.org", token: "ef01", exp: "" }
  );

  assert.deepEqual(
    parseAuthParamsFromRequest(bareUrl, "application/json", JSON.stringify({ email: "a@b.org", token: "1234", exp: 999 })),
    { email: "a@b.org", token: "1234", exp: "999" }
  );
});

// --- End-to-end Worker fetch tests ---

test("worker rejects missing or default AHBAR_HMAC_SECRET with 503", async () => {
  const worker = createWorkerHandler({ limiter: createMemoryRateLimiter() });
  const req = new Request("https://api.example.org/api/subscribers", {
    headers: { Authorization: "Bearer ahbar-default-dev-hmac-secret-key" }
  });

  const r1 = await worker.fetch(req, {});
  assert.equal(r1.status, 503);

  const r2 = await worker.fetch(req, { AHBAR_HMAC_SECRET: "ahbar-default-dev-hmac-secret-key" });
  assert.equal(r2.status, 503);
});

test("double opt-in subscribe stores verified=0, hides pending from /api/subscribers, and activates only on POST /api/confirm", async () => {
  let now = 1764380000;
  const db = createMockD1();
  const worker = createWorkerHandler({ limiter: createMemoryRateLimiter(), nowFn: () => now });
  const env = { AHBAR_HMAC_SECRET: TEST_SECRET, DB: db };

  // 1. Subscribe -> stored with verified=0, token NOT leaked in response
  const subResp = await worker.fetch(
    new Request("https://api.example.org/api/subscribe", {
      method: "POST",
      headers: { "Content-Type": "application/json", "CF-Connecting-IP": "198.51.100.10" },
      body: JSON.stringify({ email: "alice@example.org", areas: ["ai", "systems"], tags: ["rust"] })
    }),
    env
  );
  assert.equal(subResp.status, 202);
  const subJson = await subResp.json();
  assert.equal(subJson.ok, true);
  assert.equal(subJson.verified, false);
  assert.equal(subJson.pending_confirmation, true);
  assert.equal(JSON.stringify(subJson).includes("token"), false);
  assert.equal(db.subscribers.get("alice@example.org").verified, 0);

  // 2. GET /api/subscribers must NOT include unverified pending user
  const listBefore = await worker.fetch(
    new Request("https://api.example.org/api/subscribers", {
      headers: { Authorization: `Bearer ${TEST_SECRET}` }
    }),
    env
  );
  assert.equal(listBefore.status, 200);
  assert.deepEqual((await listBefore.json()).subscribers, []);

  // 3. GET /api/subscribers/pending DOES list pending user with Bearer auth
  const pendingResp = await worker.fetch(
    new Request("https://api.example.org/api/subscribers/pending", {
      headers: { Authorization: `Bearer ${TEST_SECRET}` }
    }),
    env
  );
  assert.equal(pendingResp.status, 200);
  assert.equal((await pendingResp.json()).pending.length, 1);

  // 4. GET /api/confirm renders HTML form WITHOUT setting verified=1
  const exp = now + 3600;
  const confirmToken = await signConfirmToken("alice@example.org", TEST_SECRET, exp);
  const getConfirm = await worker.fetch(
    new Request(
      `https://api.example.org/api/confirm?email=${encodeURIComponent("alice@example.org")}&exp=${exp}&token=${confirmToken}`
    ),
    env
  );
  assert.equal(getConfirm.status, 200);
  const getHtml = await getConfirm.text();
  assert.ok(getHtml.includes('<form method="POST" action="/api/confirm">'));
  assert.equal(db.subscribers.get("alice@example.org").verified, 0);

  // 5. POST /api/confirm sets verified=1
  const postConfirm = await worker.fetch(
    new Request("https://api.example.org/api/confirm", {
      method: "POST",
      headers: { "Content-Type": "application/x-www-form-urlencoded" },
      body: `email=${encodeURIComponent("alice@example.org")}&exp=${exp}&token=${confirmToken}`
    }),
    env
  );
  assert.equal(postConfirm.status, 200);
  assert.equal(db.subscribers.get("alice@example.org").verified, 1);

  // 6. Now GET /api/subscribers returns Alice
  const listAfter = await worker.fetch(
    new Request("https://api.example.org/api/subscribers", {
      headers: { Authorization: `Bearer ${TEST_SECRET}` }
    }),
    env
  );
  assert.equal((await listAfter.json()).subscribers.length, 1);

  // 7. Verified user cannot be overwritten without magic-link token
  const overwrite = await worker.fetch(
    new Request("https://api.example.org/api/subscribe", {
      method: "POST",
      headers: { "Content-Type": "application/json", "CF-Connecting-IP": "198.51.100.11" },
      body: JSON.stringify({ email: "alice@example.org", areas: ["econ"] })
    }),
    env
  );
  const owJson = await overwrite.json();
  assert.equal(owJson.requires_magic_link, true);
  assert.equal(db.subscribers.get("alice@example.org").verified, 1);
  assert.deepEqual(JSON.parse(db.subscribers.get("alice@example.org").areas_json), ["ai", "systems"]);
});

test("honeypot silently drops bot submission without writing to DB", async () => {
  const db = createMockD1();
  const worker = createWorkerHandler({ limiter: createMemoryRateLimiter() });
  const env = { AHBAR_HMAC_SECRET: TEST_SECRET, DB: db };

  const resp = await worker.fetch(
    new Request("https://api.example.org/api/subscribe", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ email: "bot@example.org", website: "https://buy-now.example" })
    }),
    env
  );
  assert.equal(resp.status, 202);
  assert.equal(db.subscribers.size, 0);
});

test("rate limiting throttles per-email across different IPs and per-IP across different emails", async () => {
  const db = createMockD1();
  const worker = createWorkerHandler({ limiter: createMemoryRateLimiter(), nowFn: () => 1764380000 });
  const env = { AHBAR_HMAC_SECRET: TEST_SECRET, DB: db };

  // Same email from 4 different IPs -> 4th attempt returns 429
  for (let i = 1; i <= 3; i++) {
    const r = await worker.fetch(
      new Request("https://api.example.org/api/subscribe", {
        method: "POST",
        headers: { "Content-Type": "application/json", "CF-Connecting-IP": `198.51.100.${i}` },
        body: JSON.stringify({ email: "target@example.org" })
      }),
      env
    );
    assert.equal(r.status, 202);
  }
  const emailLimited = await worker.fetch(
    new Request("https://api.example.org/api/subscribe", {
      method: "POST",
      headers: { "Content-Type": "application/json", "CF-Connecting-IP": "198.51.100.99" },
      body: JSON.stringify({ email: "target@example.org" })
    }),
    env
  );
  assert.equal(emailLimited.status, 429);
  assert.ok(Number(emailLimited.headers.get("Retry-After")) > 0);

  // Same IP across 11 different emails -> 11th returns 429
  for (let i = 1; i <= 10; i++) {
    const r = await worker.fetch(
      new Request("https://api.example.org/api/subscribe", {
        method: "POST",
        headers: { "Content-Type": "application/json", "CF-Connecting-IP": "203.0.113.5" },
        body: JSON.stringify({ email: `user${i}@example.org` })
      }),
      env
    );
    assert.equal(r.status, 202);
  }
  const ipLimited = await worker.fetch(
    new Request("https://api.example.org/api/subscribe", {
      method: "POST",
      headers: { "Content-Type": "application/json", "CF-Connecting-IP": "203.0.113.5" },
      body: JSON.stringify({ email: "user11@example.org" })
    }),
    env
  );
  assert.equal(ipLimited.status, 429);
});

test("unsubscribe GET never deletes subscriber; POST (RFC 8058 One-Click) deletes subscriber", async () => {
  const db = createMockD1();
  db.subscribers.set("reader@example.org", { email: "reader@example.org", verified: 1 });
  const worker = createWorkerHandler({ limiter: createMemoryRateLimiter() });
  const env = { AHBAR_HMAC_SECRET: TEST_SECRET, DB: db };
  const token = await signSubscriberToken("reader@example.org", TEST_SECRET);

  // GET /api/unsubscribe -> returns confirmation page, subscriber STILL exists
  const getResp = await worker.fetch(
    new Request(
      `https://api.example.org/api/unsubscribe?email=${encodeURIComponent("reader@example.org")}&token=${token}`
    ),
    env
  );
  assert.equal(getResp.status, 200);
  const html = await getResp.text();
  assert.ok(html.includes('<form method="POST" action="/api/unsubscribe">'));
  assert.ok(getResp.headers.get("Content-Security-Policy").includes("default-src 'none'"));
  assert.equal(db.subscribers.has("reader@example.org"), true);

  // POST /api/unsubscribe RFC 8058 (query params + List-Unsubscribe=One-Click body) -> deletes subscriber
  const postResp = await worker.fetch(
    new Request(
      `https://api.example.org/api/unsubscribe?email=${encodeURIComponent("reader@example.org")}&token=${token}`,
      {
        method: "POST",
        headers: { "Content-Type": "application/x-www-form-urlencoded" },
        body: "List-Unsubscribe=One-Click"
      }
    ),
    env
  );
  assert.equal(postResp.status, 200);
  const postJson = await postResp.json();
  assert.equal(postJson.unsubscribed, true);
  assert.equal(db.subscribers.has("reader@example.org"), false);
});

test("worker rejects oversized request body with 413 and control chars in email with 400", async () => {
  const worker = createWorkerHandler({ limiter: createMemoryRateLimiter() });
  const env = { AHBAR_HMAC_SECRET: TEST_SECRET };

  const huge = await worker.fetch(
    new Request("https://api.example.org/api/subscribe", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ email: "a@example.org", pad: "x".repeat(20000) })
    }),
    env
  );
  assert.equal(huge.status, 413);

  const crlf = await worker.fetch(
    new Request("https://api.example.org/api/subscribe", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ email: "victim@example.org\r\nBcc: evil@example.org" })
    }),
    env
  );
  assert.equal(crlf.status, 400);
});

test("cross-domain tokens, expired confirm links, and substring Bearer headers are rejected", async () => {
  const now = 1764380000;
  const db = createMockD1();
  db.subscribers.set("alice@example.org", { email: "alice@example.org", verified: 0 });
  const worker = createWorkerHandler({ limiter: createMemoryRateLimiter(), nowFn: () => now });
  const env = { AHBAR_HMAC_SECRET: TEST_SECRET, DB: db };

  const subToken = await signSubscriberToken("alice@example.org", TEST_SECRET);
  const exp = now + 3600;
  const confirmToken = await signConfirmToken("alice@example.org", TEST_SECRET, exp);
  const expiredExp = now - 10;
  const expiredConfirmToken = await signConfirmToken("alice@example.org", TEST_SECRET, expiredExp);

  // Subscriber token cannot confirm
  const badConfirm = await worker.fetch(
    new Request("https://api.example.org/api/confirm", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ email: "alice@example.org", exp, token: subToken })
    }),
    env
  );
  assert.equal(badConfirm.status, 403);
  assert.equal(db.subscribers.get("alice@example.org").verified, 0);

  // Expired confirm token rejected
  const expConfirm = await worker.fetch(
    new Request("https://api.example.org/api/confirm", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ email: "alice@example.org", exp: expiredExp, token: expiredConfirmToken })
    }),
    env
  );
  assert.equal(expConfirm.status, 403);

  // Confirm token cannot unsubscribe
  const badUnsub = await worker.fetch(
    new Request("https://api.example.org/api/unsubscribe", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ email: "alice@example.org", token: confirmToken })
    }),
    env
  );
  assert.equal(badUnsub.status, 403);
  assert.equal(db.subscribers.has("alice@example.org"), true);

  // Substring Bearer attack against /api/subscribers returns 401
  const badBearer = await worker.fetch(
    new Request("https://api.example.org/api/subscribers", {
      headers: { Authorization: `Bearer prefix-${TEST_SECRET}-suffix` }
    }),
    env
  );
  assert.equal(badBearer.status, 401);
});

test("rate limiter falls back cleanly if D1 rate_limits table is missing", async () => {
  const brokenRateDb = {
    prepare(sql) {
      return {
        bind() {
          return this;
        },
        async first() {
          if (sql.includes("rate_limits")) throw new Error("no such table: rate_limits");
          return null;
        },
        async run() {
          if (sql.includes("rate_limits")) throw new Error("no such table: rate_limits");
          return { success: true };
        }
      };
    }
  };
  const worker = createWorkerHandler({ limiter: createMemoryRateLimiter(), nowFn: () => 1764380000 });
  const env = { AHBAR_HMAC_SECRET: TEST_SECRET, DB: brokenRateDb };

  const resp = await worker.fetch(
    new Request("https://api.example.org/api/subscribe", {
      method: "POST",
      headers: { "Content-Type": "application/json", "CF-Connecting-IP": "198.51.100.77" },
      body: JSON.stringify({ email: "fallback@example.org" })
    }),
    env
  );
  assert.equal(resp.status, 202);
});

test("/api/vote rejects invalid vote value and enforces rate limit", async () => {
  const worker = createWorkerHandler({ limiter: createMemoryRateLimiter(), nowFn: () => 1764380000 });
  const env = { AHBAR_HMAC_SECRET: TEST_SECRET };

  const invalid = await worker.fetch(
    new Request("https://api.example.org/api/vote", {
      method: "POST",
      headers: { "Content-Type": "application/json", "CF-Connecting-IP": "203.0.113.9" },
      body: JSON.stringify({ item_id: "item_1", vote: "spam" })
    }),
    env
  );
  assert.equal(invalid.status, 400);

  for (let i = 0; i < 29; i++) {
    const ok = await worker.fetch(
      new Request("https://api.example.org/api/vote", {
        method: "POST",
        headers: { "Content-Type": "application/json", "CF-Connecting-IP": "203.0.113.9" },
        body: JSON.stringify({ item_id: "item_1", vote: "signal" })
      }),
      env
    );
    assert.equal(ok.status, 200);
  }
  // 31st request (1 invalid + 29 valid = 30 already counted) triggers 429
  const limited = await worker.fetch(
    new Request("https://api.example.org/api/vote", {
      method: "POST",
      headers: { "Content-Type": "application/json", "CF-Connecting-IP": "203.0.113.9" },
      body: JSON.stringify({ item_id: "item_1", vote: "noise" })
    }),
    env
  );
  assert.equal(limited.status, 429);
});

test("subscribers schema defines lang column (default 'tr') and worker persists/updates lang", async () => {
  const schema = fs.readFileSync(new URL("./schema.sql", import.meta.url), "utf8");
  assert.match(schema, /lang\s+TEXT\s+NOT\s+NULL\s+DEFAULT\s+'tr'/i);

  assert.equal(sanitizeLang("en"), "en");
  assert.equal(sanitizeLang(" TR "), "tr");
  assert.equal(sanitizeLang("de"), "tr");
  assert.equal(sanitizeLang(undefined), "tr");

  const now = 1764380000;
  const db = createMockD1();
  const worker = createWorkerHandler({ limiter: createMemoryRateLimiter(), nowFn: () => now });
  const env = { AHBAR_HMAC_SECRET: TEST_SECRET, DB: db };

  // Subscribe with lang="en" and another with omitted lang (defaults to "tr")
  const rEn = await worker.fetch(
    new Request("https://api.example.org/api/subscribe", {
      method: "POST",
      headers: { "Content-Type": "application/json", "CF-Connecting-IP": "198.51.100.31" },
      body: JSON.stringify({ email: "en-user@example.org", lang: "en" })
    }),
    env
  );
  assert.equal(rEn.status, 202);
  assert.equal(db.subscribers.get("en-user@example.org").lang, "en");

  const rDef = await worker.fetch(
    new Request("https://api.example.org/api/subscribe", {
      method: "POST",
      headers: { "Content-Type": "application/json", "CF-Connecting-IP": "198.51.100.32" },
      body: JSON.stringify({ email: "tr-user@example.org" })
    }),
    env
  );
  assert.equal(rDef.status, 202);
  assert.equal(db.subscribers.get("tr-user@example.org").lang, "tr");

  // Confirm both and check /api/subscribers returns lang
  const exp = now + 3600;
  for (const em of ["en-user@example.org", "tr-user@example.org"]) {
    const tok = await signConfirmToken(em, TEST_SECRET, exp);
    const c = await worker.fetch(
      new Request("https://api.example.org/api/confirm", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ email: em, exp, token: tok })
      }),
      env
    );
    assert.equal(c.status, 200);
  }

  const listResp = await worker.fetch(
    new Request("https://api.example.org/api/subscribers", {
      headers: { Authorization: `Bearer ${TEST_SECRET}` }
    }),
    env
  );
  assert.equal(listResp.status, 200);
  const { subscribers } = await listResp.json();
  const byEmail = Object.fromEntries(subscribers.map((s) => [s.email, s.lang]));
  assert.deepEqual(byEmail, {
    "en-user@example.org": "en",
    "tr-user@example.org": "tr"
  });

  // Update lang via valid magic-link token
  const subTok = await signSubscriberToken("en-user@example.org", TEST_SECRET);
  const upd = await worker.fetch(
    new Request("https://api.example.org/api/subscribe", {
      method: "POST",
      headers: { "Content-Type": "application/json", "CF-Connecting-IP": "198.51.100.33" },
      body: JSON.stringify({ email: "en-user@example.org", token: subTok, lang: "tr" })
    }),
    env
  );
  assert.equal(upd.status, 200);
  assert.equal(db.subscribers.get("en-user@example.org").lang, "tr");
});

test("every preference value offered by the subscribe form survives the worker unchanged", async () => {
  const html = fs.readFileSync(new URL("../index.html", import.meta.url), "utf8");
  const optionsOf = (id) => {
    const block = html.match(new RegExp(`<select id="${id}">([\\s\\S]*?)</select>`));
    assert.ok(block, `#${id} exists in index.html`);
    return [...block[1].matchAll(/<option value="([^"]+)"/g)].map((m) => m[1]);
  };
  const fields = [
    ["sub-density", "density", "density"],
    ["sub-mode", "mode", "mode"],
    ["sub-freq", "frequency", "frequency"],
    ["sub-cfilter", "content_filter", "contentFilter"]
  ];
  for (const [id, field, key] of fields) {
    const values = optionsOf(id);
    assert.ok(values.length >= 2, `#${id} offers choices`);
    for (const v of values) assert.equal(sanitizePreferences({ [field]: v })[key], v);
  }

  const db = createMockD1();
  const worker = createWorkerHandler({ limiter: createMemoryRateLimiter(), nowFn: () => 1764380000 });
  const res = await worker.fetch(
    new Request("https://api.example.org/api/subscribe", {
      method: "POST",
      headers: { "Content-Type": "application/json", "CF-Connecting-IP": "198.51.100.40" },
      body: JSON.stringify({ email: "form@example.org", frequency: "weekdays-only", content_filter: "papers-only" })
    }),
    { AHBAR_HMAC_SECRET: TEST_SECRET, DB: db }
  );
  assert.equal(res.status, 202);
  assert.equal(db.subscribers.get("form@example.org").frequency, "weekdays-only");
  assert.equal(db.subscribers.get("form@example.org").content_filter, "papers-only");
});

test("legacy snake_case preferences are normalized and unknown values fall back", () => {
  assert.deepEqual(
    sanitizePreferences({ density: "three_per_area", frequency: "weekend_only", content_filter: "code_only", mode: "hybrid" }),
    { mode: "hybrid", density: "three-per-area", frequency: "weekend-only", contentFilter: "code-only" }
  );
  assert.deepEqual(sanitizePreferences({ frequency: "hourly", content_filter: 7, mode: null }), {
    mode: "standard", density: "three-per-area", frequency: "daily", contentFilter: "all"
  });
  assert.deepEqual(sanitizePreferences(undefined), sanitizePreferences({}));
});
