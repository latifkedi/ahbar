// Ahbar — Cloudflare Worker + D1 Edge API for Passwordless Subscriptions & Signal/Noise Votes
// Mirrors crates/api (local-dev reference) with production security hardening:
// - Mandatory non-default AHBAR_HMAC_SECRET
// - Double opt-in subscriptions (verified = 0 until HMAC-signed confirmation POST)
// - IP & per-email rate limiting + honeypot trap
// - Constant-time Bearer token & HMAC comparisons
// - RFC 8058 One-Click Unsubscribe (GET renders confirmation page, POST deletes)
// - Strict email validation rejecting control characters before trimming

const MAX_BODY_BYTES = 16 * 1024;
const CONFIRM_TTL_SECONDS = 48 * 3600;
const MIN_SECRET_LENGTH = 16;

const ALLOWED_AREAS = [
  "cs",
  "ai",
  "math",
  "physics",
  "systems",
  "bio",
  "crypto",
  "econ",
  "geopolitics",
  "philosophy"
];
const ALLOWED_AREA_SET = new Set(ALLOWED_AREAS);
const ALLOWED_MODES = new Set(["standard", "personalized", "hybrid"]);
// Canonical spelling is kebab-case: it is what the form (index.html) sends and what the engine's
// serde enums serialize. Older rows and clients used snake_case; `sanitizeChoice` accepts both.
const ALLOWED_DENSITIES = new Set(["three-per-area", "compact", "comprehensive"]);
const ALLOWED_FREQUENCIES = new Set(["daily", "weekdays-only", "weekend-only"]);
const ALLOWED_CONTENT_FILTERS = new Set(["all", "papers-only", "code-only"]);
const ALLOWED_LANGS = new Set(["tr", "en"]);

const HONEYPOT_FIELDS = ["website", "company", "hp", "_gotcha"];

const FORBIDDEN_DEFAULT_SECRETS = new Set([
  "ahbar-default-dev-hmac-secret-key",
  "changeme",
  "change-me",
  "secret",
  "default",
  "dev",
  "test",
  "password",
  "example"
]);

const SUBSCRIBE_IP_LIMIT = { max: 10, windowSec: 600 };
const SUBSCRIBE_EMAIL_LIMIT = { max: 3, windowSec: 3600 };
const VOTE_IP_LIMIT = { max: 30, windowSec: 600 };

const CORS_HEADERS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
  "Access-Control-Allow-Headers": "Content-Type, Authorization",
  "X-Content-Type-Options": "nosniff",
  "Referrer-Policy": "no-referrer"
};

const API_SECURITY_HEADERS = {
  ...CORS_HEADERS,
  "Cache-Control": "no-store"
};

const HTML_SECURITY_HEADERS = {
  "Content-Type": "text/html; charset=utf-8",
  "Content-Security-Policy":
    "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'",
  "X-Content-Type-Options": "nosniff",
  "Referrer-Policy": "no-referrer",
  "Cache-Control": "no-store"
};

const CONTROL_CHAR_RE = /[\x00-\x1F\x7F\u0080-\u009F\u2028\u2029]/;
const LOCAL_PART_RE = /^[A-Za-z0-9.!#$%&'*+/=?^_`{|}~-]+$/;
const DOMAIN_LABEL_RE = /^[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?$/;
const TLD_RE = /^[A-Za-z]{2,}$/;
const HEX_32_RE = /^[0-9a-f]{32}$/;

const textEncoder = new TextEncoder();

export function hasControlChars(raw) {
  return typeof raw !== "string" || CONTROL_CHAR_RE.test(raw);
}

export function isValidEmail(raw) {
  if (typeof raw !== "string") return false;
  // Reject control characters (CR, LF, NUL, TAB, C1, Unicode line/para separators) BEFORE trim()
  if (hasControlChars(raw)) return false;
  const s = raw.trim();
  if (s.length < 5 || s.length > 254 || /\s/.test(s)) return false;
  const parts = s.split("@");
  if (parts.length !== 2) return false;
  const [local, domain] = parts;
  if (
    !local ||
    local.length > 64 ||
    local.startsWith(".") ||
    local.endsWith(".") ||
    local.includes("..") ||
    !LOCAL_PART_RE.test(local)
  ) {
    return false;
  }
  if (
    domain.length < 3 ||
    domain.length > 253 ||
    !domain.includes(".") ||
    domain.startsWith(".") ||
    domain.endsWith(".") ||
    domain.includes("..")
  ) {
    return false;
  }
  const labels = domain.split(".");
  if (labels.length < 2) return false;
  for (const label of labels) {
    if (!DOMAIN_LABEL_RE.test(label)) return false;
  }
  return TLD_RE.test(labels[labels.length - 1]);
}

export function constantTimeEqual(a, b) {
  if (typeof a !== "string" || typeof b !== "string") {
    return false;
  }
  const ab = textEncoder.encode(a);
  const bb = textEncoder.encode(b);
  const len = Math.max(ab.length, bb.length);
  let diff = ab.length ^ bb.length;
  for (let i = 0; i < len; i++) {
    diff |= (ab[i] ?? 0) ^ (bb[i] ?? 0);
  }
  return diff === 0;
}

export function resolveHmacSecret(env) {
  const raw = env && typeof env.AHBAR_HMAC_SECRET === "string" ? env.AHBAR_HMAC_SECRET : "";
  if (hasControlChars(raw)) return null;
  const trimmed = raw.trim();
  if (trimmed.length < MIN_SECRET_LENGTH) return null;
  if (FORBIDDEN_DEFAULT_SECRETS.has(trimmed.toLowerCase())) return null;
  return trimmed;
}

export function verifyBearerToken(authHeader, expectedSecret) {
  const validSecret = resolveHmacSecret({ AHBAR_HMAC_SECRET: expectedSecret });
  if (!validSecret) return false;
  if (typeof authHeader !== "string" || hasControlChars(authHeader)) return false;
  if (!authHeader.startsWith("Bearer ")) return false;
  const token = authHeader.slice(7);
  if (!token || /\s/.test(token)) return false;
  return constantTimeEqual(token, validSecret);
}

async function hmacHex16(message, secret) {
  const validSecret = resolveHmacSecret({ AHBAR_HMAC_SECRET: secret });
  if (!validSecret) {
    throw new Error("AHBAR_HMAC_SECRET is missing, too short, or set to a forbidden default");
  }
  const key = await crypto.subtle.importKey(
    "raw",
    textEncoder.encode(validSecret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"]
  );
  const sig = await crypto.subtle.sign("HMAC", key, textEncoder.encode(message));
  return Array.from(new Uint8Array(sig).slice(0, 16))
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("");
}

// Identical to crates/shared/src/auth.rs: HMAC-SHA256("ahbar:v1:" + lowercase_email) truncated to 16 bytes (32 hex chars)
export async function signSubscriberToken(email, secret) {
  const normalized = (email || "").trim().toLowerCase();
  return hmacHex16(`ahbar:v1:${normalized}`, secret);
}

// Domain-separated + expiring confirmation token for Double Opt-in
export async function signConfirmToken(email, secret, expiresAtSec) {
  if (!Number.isSafeInteger(expiresAtSec) || expiresAtSec <= 0) {
    throw new Error("Invalid expiresAtSec");
  }
  const normalized = (email || "").trim().toLowerCase();
  return hmacHex16(`ahbar:confirm:v1:${normalized}:${expiresAtSec}`, secret);
}

export async function verifyConfirmToken(
  email,
  token,
  expiresAtSec,
  secret,
  nowSec = Math.floor(Date.now() / 1000)
) {
  if (!isValidEmail(email)) return { ok: false, reason: "invalid_email" };
  if (!Number.isSafeInteger(expiresAtSec) || expiresAtSec <= 0) {
    return { ok: false, reason: "invalid_expiry" };
  }
  if (expiresAtSec < nowSec) {
    return { ok: false, reason: "expired" };
  }
  if (typeof token !== "string" || hasControlChars(token)) {
    return { ok: false, reason: "invalid_token" };
  }
  const normalizedToken = token.trim().toLowerCase();
  if (!HEX_32_RE.test(normalizedToken)) {
    return { ok: false, reason: "invalid_token" };
  }
  const expected = await signConfirmToken(email, secret, expiresAtSec);
  if (!constantTimeEqual(normalizedToken, expected)) {
    return { ok: false, reason: "invalid_signature" };
  }
  return { ok: true, reason: "ok" };
}

export function isHoneypotTriggered(body) {
  if (!body || typeof body !== "object") return false;
  for (const field of HONEYPOT_FIELDS) {
    const val = body[field];
    if (typeof val === "string" && val.trim().length > 0) return true;
    if (typeof val === "number" || val === true) return true;
  }
  return false;
}

export function sanitizeAreas(raw) {
  if (!Array.isArray(raw)) return [...ALLOWED_AREAS];
  const seen = new Set();
  const out = [];
  for (const item of raw) {
    if (typeof item === "string" && ALLOWED_AREA_SET.has(item) && !seen.has(item)) {
      seen.add(item);
      out.push(item);
      if (out.length >= ALLOWED_AREAS.length) break;
    }
  }
  return out.length > 0 ? out : [...ALLOWED_AREAS];
}

export function sanitizeTags(raw) {
  if (!Array.isArray(raw)) return [];
  const seen = new Set();
  const out = [];
  for (const item of raw) {
    if (typeof item === "string" && /^[A-Za-z0-9_-]{1,40}$/.test(item) && !seen.has(item)) {
      seen.add(item);
      out.push(item);
      if (out.length >= 30) break;
    }
  }
  return out;
}

function sanitizeChoice(raw, allowed, fallback) {
  if (typeof raw !== "string") return fallback;
  const normalized = raw.trim().toLowerCase().replace(/_/g, "-");
  return allowed.has(normalized) ? normalized : fallback;
}

export function sanitizePreferences(body) {
  return {
    mode: sanitizeChoice(body?.mode, ALLOWED_MODES, "standard"),
    density: sanitizeChoice(body?.density, ALLOWED_DENSITIES, "three-per-area"),
    frequency: sanitizeChoice(body?.frequency, ALLOWED_FREQUENCIES, "daily"),
    contentFilter: sanitizeChoice(body?.content_filter, ALLOWED_CONTENT_FILTERS, "all")
  };
}

export function sanitizeLang(raw) {
  if (typeof raw !== "string") return "tr";
  const normalized = raw.trim().toLowerCase();
  return ALLOWED_LANGS.has(normalized) ? normalized : "tr";
}

export function escapeHtml(str) {
  return String(str ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

export function escapeXml(str) {
  return String(str ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&apos;");
}

export function sanitizeHttpUrl(raw, fallback) {
  if (typeof raw !== "string" || hasControlChars(raw)) return fallback;
  const trimmed = raw.trim();
  if (/^https?:\/\//i.test(trimmed)) return trimmed;
  return fallback;
}

export function createMemoryRateLimiter({ maxEntries = 10000 } = {}) {
  const buckets = new Map();

  function sweep(nowSec) {
    for (const [k, entry] of buckets) {
      if (nowSec - entry.windowStart >= entry.windowSec) {
        buckets.delete(k);
      }
    }
  }

  return {
    check(key, limit, windowSec, nowSec = Math.floor(Date.now() / 1000)) {
      const existing = buckets.get(key);
      if (!existing || nowSec - existing.windowStart >= windowSec) {
        if (buckets.size >= maxEntries) {
          sweep(nowSec);
          if (buckets.size >= maxEntries) {
            const oldestKey = buckets.keys().next().value;
            if (oldestKey !== undefined) buckets.delete(oldestKey);
          }
        }
        buckets.set(key, { count: 1, windowStart: nowSec, windowSec });
        return { allowed: true, remaining: Math.max(0, limit - 1), retryAfterSec: 0 };
      }

      if (existing.count >= limit) {
        const retryAfterSec = Math.max(1, windowSec - (nowSec - existing.windowStart));
        return { allowed: false, remaining: 0, retryAfterSec };
      }

      existing.count += 1;
      return { allowed: true, remaining: Math.max(0, limit - existing.count), retryAfterSec: 0 };
    },
    size() {
      return buckets.size;
    },
    clear() {
      buckets.clear();
    }
  };
}

const defaultMemoryLimiter = createMemoryRateLimiter();

async function checkRateLimit(env, limiter, key, limit, windowSec, nowSec) {
  if (env && env.DB) {
    try {
      const row = await env.DB.prepare(
        "SELECT count, window_start FROM rate_limits WHERE key = ?1"
      )
        .bind(key)
        .first();

      if (!row || nowSec - Number(row.window_start) >= windowSec) {
        await env.DB.prepare(
          `INSERT INTO rate_limits (key, count, window_start)
           VALUES (?1, 1, ?2)
           ON CONFLICT(key) DO UPDATE SET count = 1, window_start = excluded.window_start`
        )
          .bind(key, nowSec)
          .run();
        return { allowed: true, remaining: Math.max(0, limit - 1), retryAfterSec: 0 };
      }

      const count = Number(row.count);
      const windowStart = Number(row.window_start);
      if (count >= limit) {
        const retryAfterSec = Math.max(1, windowSec - (nowSec - windowStart));
        return { allowed: false, remaining: 0, retryAfterSec };
      }

      await env.DB.prepare("UPDATE rate_limits SET count = count + 1 WHERE key = ?1")
        .bind(key)
        .run();
      return { allowed: true, remaining: Math.max(0, limit - (count + 1)), retryAfterSec: 0 };
    } catch {
      // Fall back cleanly if rate_limits table has not been migrated yet
      return limiter.check(key, limit, windowSec, nowSec);
    }
  }
  return limiter.check(key, limit, windowSec, nowSec);
}

export function parseAuthParamsFromRequest(url, contentType, rawBody) {
  let email = url.searchParams.get("email") ?? "";
  let token = url.searchParams.get("token") ?? "";
  let exp = url.searchParams.get("exp") ?? "";

  const ct = (contentType || "").toLowerCase();
  if ((!email || !token || !exp) && rawBody && rawBody.length > 0) {
    if (ct.includes("application/json")) {
      try {
        const parsed = JSON.parse(rawBody);
        if (parsed && typeof parsed === "object") {
          if (!email && typeof parsed.email === "string") email = parsed.email;
          if (!token && typeof parsed.token === "string") token = parsed.token;
          if (!exp && (typeof parsed.exp === "number" || typeof parsed.exp === "string")) {
            exp = String(parsed.exp);
          }
        }
      } catch {
        // Ignore malformed JSON when query parameters may still be present
      }
    } else if (ct.includes("application/x-www-form-urlencoded")) {
      const form = new URLSearchParams(rawBody);
      if (!email && form.has("email")) email = form.get("email") ?? "";
      if (!token && form.has("token")) token = form.get("token") ?? "";
      if (!exp && form.has("exp")) exp = form.get("exp") ?? "";
    }
  }

  return { email, token, exp };
}

async function readBoundedText(request, maxBytes = MAX_BODY_BYTES) {
  const contentLengthHeader = request.headers.get("Content-Length");
  if (contentLengthHeader !== null) {
    const declared = Number(contentLengthHeader);
    if (!Number.isFinite(declared) || declared < 0 || declared > maxBytes) {
      return { ok: false, status: 413, error: "Payload too large" };
    }
  }

  if (!request.body) {
    return { ok: true, text: "" };
  }

  const reader = request.body.getReader();
  const chunks = [];
  let total = 0;

  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      total += value.byteLength;
      if (total > maxBytes) {
        try {
          await reader.cancel();
        } catch {
          // ignore cancel errors
        }
        return { ok: false, status: 413, error: "Payload too large" };
      }
      chunks.push(value);
    }
  } finally {
    reader.releaseLock();
  }

  const merged = new Uint8Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    merged.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return { ok: true, text: new TextDecoder().decode(merged) };
}

function prefersHtml(request) {
  const accept = (request.headers.get("Accept") || "").toLowerCase();
  return accept.includes("text/html") && !accept.includes("application/json");
}

function renderActionPage({ title, heading, bodyText, actionPath, fields, buttonLabel }) {
  const hiddenInputs = (fields || [])
    .map(
      ([name, value]) =>
        `<input type="hidden" name="${escapeHtml(name)}" value="${escapeHtml(value)}">`
    )
    .join("");
  const formHtml = actionPath
    ? `<form method="POST" action="${escapeHtml(actionPath)}">${hiddenInputs}<button type="submit">${escapeHtml(buttonLabel)}</button></form>`
    : "";

  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>${escapeHtml(title)}</title>
<style>
  body{font-family:Georgia,serif;background:#f8f6f0;color:#181714;max-width:520px;margin:64px auto;padding:0 20px;line-height:1.55}
  h1{font-size:22px;margin:0 0 12px}
  p{margin:0 0 20px;color:#4f4a3e}
  button{background:#b83a24;color:#fff;border:0;padding:12px 20px;font-size:15px;cursor:pointer;border-radius:3px}
</style>
</head>
<body>
  <h1>${escapeHtml(heading)}</h1>
  <p>${escapeHtml(bodyText)}</p>
  ${formHtml}
</body>
</html>`;
}

async function maybeSendConfirmationEmail(env, email, confirmUrl) {
  const fromEmail = typeof env?.AHBAR_FROM_EMAIL === "string" ? env.AHBAR_FROM_EMAIL.trim() : "";
  if (!fromEmail || hasControlChars(fromEmail)) return false;

  const subject = "Ahbar — Aboneliğinizi Onaylayın / Confirm Your Subscription";
  const text =
    `Ahbar günlük bülten aboneliğinizi onaylamak için aşağıdaki bağlantıyı açın (48 saat geçerlidir):\n\n` +
    `${confirmUrl}\n\n` +
    `Bu isteği siz yapmadıysanız bu e-postayı yok sayabilirsiniz.`;
  const html =
    `<p>Ahbar günlük bülten aboneliğinizi onaylamak için aşağıdaki bağlantıyı açın (48 saat geçerlidir):</p>` +
    `<p><a href="${escapeHtml(confirmUrl)}">Aboneliği Onayla / Confirm Subscription</a></p>` +
    `<p>Bu isteği siz yapmadıysanız bu e-postayı yok sayabilirsiniz.</p>`;

  if (env.BREVO_API_KEY) {
    try {
      const resp = await fetch("https://api.brevo.com/v3/smtp/email", {
        method: "POST",
        headers: {
          "api-key": env.BREVO_API_KEY,
          "Content-Type": "application/json"
        },
        body: JSON.stringify({
          sender: { name: "Ahbar", email: fromEmail },
          to: [{ email }],
          subject,
          textContent: text,
          htmlContent: html
        })
      });
      if (resp.ok) return true;
    } catch {
      // fall through
    }
  }

  if (env.RESEND_API_KEY) {
    try {
      const resp = await fetch("https://api.resend.com/emails", {
        method: "POST",
        headers: {
          Authorization: `Bearer ${env.RESEND_API_KEY}`,
          "Content-Type": "application/json"
        },
        body: JSON.stringify({
          from: `Ahbar <${fromEmail}>`,
          to: [email],
          subject,
          text,
          html
        })
      });
      if (resp.ok) return true;
    } catch {
      // ignore delivery failure; record stays pending (verified=0)
    }
  }

  return false;
}

function misconfiguredResponse() {
  return Response.json(
    { ok: false, error: "Server misconfigured: AHBAR_HMAC_SECRET must be set to a strong non-default secret" },
    { status: 503, headers: API_SECURITY_HEADERS }
  );
}

export function createWorkerHandler({ limiter = defaultMemoryLimiter, nowFn = () => Math.floor(Date.now() / 1000) } = {}) {
  return {
    async fetch(request, env = {}) {
      if (request.method === "OPTIONS") {
        return new Response(null, { status: 204, headers: CORS_HEADERS });
      }

      const url = new URL(request.url);
      const nowSec = nowFn();

      // 1. POST /api/subscribe (Double opt-in creation or authenticated preference update)
      if (request.method === "POST" && url.pathname === "/api/subscribe") {
        const secret = resolveHmacSecret(env);
        if (!secret) return misconfiguredResponse();

        const raw = await readBoundedText(request);
        if (!raw.ok) {
          return Response.json({ ok: false, error: raw.error }, { status: raw.status, headers: API_SECURITY_HEADERS });
        }

        let body;
        try {
          body = JSON.parse(raw.text);
        } catch {
          return Response.json({ ok: false, error: "Invalid JSON" }, { status: 400, headers: API_SECURITY_HEADERS });
        }
        if (!body || typeof body !== "object" || Array.isArray(body)) {
          return Response.json({ ok: false, error: "Invalid JSON object" }, { status: 400, headers: API_SECURITY_HEADERS });
        }

        // Silent honeypot drop (never writes to DB or sends email)
        if (isHoneypotTriggered(body)) {
          return Response.json(
            {
              ok: true,
              pending_confirmation: true,
              message: "Please check your inbox to confirm your Ahbar subscription."
            },
            { status: 202, headers: API_SECURITY_HEADERS }
          );
        }

        if (!isValidEmail(body.email)) {
          return Response.json({ ok: false, message: "Invalid email address" }, { status: 400, headers: API_SECURITY_HEADERS });
        }
        const email = body.email.trim().toLowerCase();

        // Rate limit per IP and per email (hashed keys)
        const ip = request.headers.get("CF-Connecting-IP") || "unknown";
        const ipKey = `rl:sub:ip:${await hmacHex16(`ip:${ip}`, secret)}`;
        const ipRate = await checkRateLimit(
          env,
          limiter,
          ipKey,
          SUBSCRIBE_IP_LIMIT.max,
          SUBSCRIBE_IP_LIMIT.windowSec,
          nowSec
        );
        if (!ipRate.allowed) {
          return Response.json(
            { ok: false, error: "Too many requests from this IP. Please try again later." },
            {
              status: 429,
              headers: { ...API_SECURITY_HEADERS, "Retry-After": String(ipRate.retryAfterSec) }
            }
          );
        }

        const emailKey = `rl:sub:email:${await hmacHex16(`email:${email}`, secret)}`;
        const emailRate = await checkRateLimit(
          env,
          limiter,
          emailKey,
          SUBSCRIBE_EMAIL_LIMIT.max,
          SUBSCRIBE_EMAIL_LIMIT.windowSec,
          nowSec
        );
        if (!emailRate.allowed) {
          return Response.json(
            { ok: false, error: "Too many subscription attempts for this email. Please try again later." },
            {
              status: 429,
              headers: { ...API_SECURITY_HEADERS, "Retry-After": String(emailRate.retryAfterSec) }
            }
          );
        }

        const expectedToken = await signSubscriberToken(email, secret);
        const hasValidToken =
          typeof body.token === "string" &&
          !hasControlChars(body.token) &&
          constantTimeEqual(body.token.trim().toLowerCase(), expectedToken);

        const { mode, density, frequency, contentFilter } = sanitizePreferences(body);
        const safeAreas = sanitizeAreas(body.areas);
        const safeTags = sanitizeTags(body.tags);
        const areasJson = JSON.stringify(safeAreas);
        const tagsJson = JSON.stringify(safeTags);
        const lang = sanitizeLang(body.lang);

        if (env.DB) {
          const existing = await env.DB.prepare("SELECT email, verified FROM subscribers WHERE email = ?1")
            .bind(email)
            .first();

          if (existing && Number(existing.verified) === 1) {
            if (!hasValidToken) {
              return Response.json(
                {
                  ok: true,
                  email,
                  requires_magic_link: true,
                  message: "This address is already subscribed. Use the magic link in your email to modify preferences."
                },
                { headers: API_SECURITY_HEADERS }
              );
            }

            await env.DB.prepare(
              `UPDATE subscribers
               SET mode = ?2, density = ?3, frequency = ?4, content_filter = ?5,
                   areas_json = ?6, tags_json = ?7, lang = ?8, updated_at = datetime('now')
               WHERE email = ?1`
            )
              .bind(email, mode, density, frequency, contentFilter, areasJson, tagsJson, lang)
              .run();

            return Response.json(
              {
                ok: true,
                email,
                verified: true,
                message: "Preferences saved. Your passwordless daily dispatch is active."
              },
              { headers: API_SECURITY_HEADERS }
            );
          }

          if (!existing) {
            await env.DB.prepare(
              `INSERT INTO subscribers (email, mode, density, frequency, content_filter, areas_json, tags_json, lang, verified, updated_at)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, datetime('now'))`
            )
              .bind(email, mode, density, frequency, contentFilter, areasJson, tagsJson, lang)
              .run();
          }
        }

        const exp = nowSec + CONFIRM_TTL_SECONDS;
        const confirmToken = await signConfirmToken(email, secret, exp);
        const confirmUrl = `${url.origin}/api/confirm?email=${encodeURIComponent(email)}&exp=${exp}&token=${confirmToken}`;
        const confirmationSent = await maybeSendConfirmationEmail(env, email, confirmUrl);

        return Response.json(
          {
            ok: true,
            email,
            verified: false,
            pending_confirmation: true,
            confirmation_sent: confirmationSent,
            message: confirmationSent
              ? "Confirmation link sent. Please confirm your subscription from your inbox."
              : "Subscription recorded as pending confirmation. Confirmation email delivery awaits mailer configuration."
          },
          { status: 202, headers: API_SECURITY_HEADERS }
        );
      }

      // 2. GET /api/confirm (Renders confirmation form without mutating state)
      //    POST /api/confirm (Verifies HMAC confirmation link and sets verified = 1)
      if (url.pathname === "/api/confirm" && (request.method === "GET" || request.method === "POST")) {
        const secret = resolveHmacSecret(env);
        if (!secret) return misconfiguredResponse();

        let rawBody = "";
        if (request.method === "POST") {
          const raw = await readBoundedText(request);
          if (!raw.ok) {
            return Response.json({ ok: false, error: raw.error }, { status: raw.status, headers: API_SECURITY_HEADERS });
          }
          rawBody = raw.text;
        }

        const { email: rawEmail, token: rawToken, exp: rawExp } = parseAuthParamsFromRequest(
          url,
          request.headers.get("Content-Type"),
          rawBody
        );
        const expNum = /^\d+$/.test(rawExp.trim()) ? Number(rawExp.trim()) : NaN;
        const check = await verifyConfirmToken(rawEmail, rawToken, expNum, secret, nowSec);
        if (!check.ok) {
          const msg =
            check.reason === "expired"
              ? "Confirmation link has expired. Please subscribe again."
              : "Invalid confirmation signature.";
          if (prefersHtml(request)) {
            return new Response(
              renderActionPage({ title: "Ahbar — Invalid Link", heading: "Invalid or Expired Link", bodyText: msg }),
              { status: 403, headers: HTML_SECURITY_HEADERS }
            );
          }
          return Response.json({ ok: false, message: msg }, { status: 403, headers: API_SECURITY_HEADERS });
        }

        const email = rawEmail.trim().toLowerCase();
        const token = rawToken.trim().toLowerCase();

        if (request.method === "GET") {
          const html = renderActionPage({
            title: "Ahbar — Confirm Subscription",
            heading: "Confirm your Ahbar subscription",
            bodyText: `Click below to activate daily dispatches for ${email}.`,
            actionPath: "/api/confirm",
            fields: [
              ["email", email],
              ["exp", String(expNum)],
              ["token", token]
            ],
            buttonLabel: "Confirm Subscription"
          });
          return new Response(html, { status: 200, headers: HTML_SECURITY_HEADERS });
        }

        if (env.DB) {
          const existing = await env.DB.prepare("SELECT email, verified FROM subscribers WHERE email = ?1")
            .bind(email)
            .first();
          if (!existing) {
            return Response.json(
              { ok: false, message: "Pending subscription not found." },
              { status: 404, headers: API_SECURITY_HEADERS }
            );
          }
          if (Number(existing.verified) !== 1) {
            await env.DB.prepare(
              "UPDATE subscribers SET verified = 1, updated_at = datetime('now') WHERE email = ?1"
            )
              .bind(email)
              .run();
          }
        }

        if (env.RESEND_API_KEY && env.RESEND_AUDIENCE_ID) {
          try {
            await fetch(`https://api.resend.com/audiences/${env.RESEND_AUDIENCE_ID}/contacts`, {
              method: "POST",
              headers: {
                Authorization: `Bearer ${env.RESEND_API_KEY}`,
                "Content-Type": "application/json"
              },
              body: JSON.stringify({ email, unsubscribed: false })
            });
          } catch {
            // ignore background audience sync errors
          }
        }

        if (prefersHtml(request)) {
          return new Response(
            renderActionPage({
              title: "Ahbar — Subscription Confirmed",
              heading: "Subscription confirmed",
              bodyText: `${email} is now subscribed to Ahbar.`
            }),
            { status: 200, headers: HTML_SECURITY_HEADERS }
          );
        }

        return Response.json(
          { ok: true, confirmed: true, email, message: "Subscription confirmed." },
          { headers: API_SECURITY_HEADERS }
        );
      }

      // 3. GET /api/unsubscribe (Renders confirmation page; NEVER mutates state)
      //    POST /api/unsubscribe (RFC 8058 One-Click, form POST, or JSON POST deletes subscriber)
      if (url.pathname === "/api/unsubscribe" && (request.method === "GET" || request.method === "POST")) {
        const secret = resolveHmacSecret(env);
        if (!secret) return misconfiguredResponse();

        let rawBody = "";
        if (request.method === "POST") {
          const raw = await readBoundedText(request);
          if (!raw.ok) {
            return Response.json({ ok: false, error: raw.error }, { status: raw.status, headers: API_SECURITY_HEADERS });
          }
          rawBody = raw.text;
        }

        const { email: rawEmail, token: rawToken } = parseAuthParamsFromRequest(
          url,
          request.headers.get("Content-Type"),
          rawBody
        );

        const emailValid = isValidEmail(rawEmail);
        const tokenValidFormat =
          typeof rawToken === "string" && !hasControlChars(rawToken) && HEX_32_RE.test(rawToken.trim().toLowerCase());
        const normalizedEmail = emailValid ? rawEmail.trim().toLowerCase() : "";
        const normalizedToken = tokenValidFormat ? rawToken.trim().toLowerCase() : "";
        const expected = emailValid ? await signSubscriberToken(normalizedEmail, secret) : "";

        if (!emailValid || !tokenValidFormat || !constantTimeEqual(normalizedToken, expected)) {
          if (request.method === "GET" && prefersHtml(request)) {
            return new Response(
              renderActionPage({
                title: "Ahbar — Invalid Unsubscribe Link",
                heading: "Invalid unsubscribe link",
                bodyText: "This unsubscribe link is invalid or malformed."
              }),
              { status: 403, headers: HTML_SECURITY_HEADERS }
            );
          }
          return Response.json(
            { ok: false, message: "Invalid unsubscribe signature" },
            { status: 403, headers: API_SECURITY_HEADERS }
          );
        }

        if (request.method === "GET") {
          const html = renderActionPage({
            title: "Ahbar — Unsubscribe",
            heading: "Unsubscribe from Ahbar",
            bodyText: `Confirm that you want to unsubscribe ${normalizedEmail} from daily dispatches.`,
            actionPath: "/api/unsubscribe",
            fields: [
              ["email", normalizedEmail],
              ["token", normalizedToken]
            ],
            buttonLabel: "Confirm Unsubscribe"
          });
          return new Response(html, { status: 200, headers: HTML_SECURITY_HEADERS });
        }

        if (env.DB) {
          await env.DB.prepare("DELETE FROM subscribers WHERE email = ?1").bind(normalizedEmail).run();
        }

        if (prefersHtml(request)) {
          return new Response(
            renderActionPage({
              title: "Ahbar — Unsubscribed",
              heading: "You have been unsubscribed",
              bodyText: `${normalizedEmail} has been removed from Ahbar.`
            }),
            { status: 200, headers: HTML_SECURITY_HEADERS }
          );
        }

        return Response.json(
          { ok: true, unsubscribed: true, message: `Unsubscribed ${normalizedEmail} from Ahbar.` },
          { headers: API_SECURITY_HEADERS }
        );
      }

      // 4. POST /api/vote (Signal / Noise item feedback)
      if (request.method === "POST" && url.pathname === "/api/vote") {
        const secret = resolveHmacSecret(env);
        if (!secret) return misconfiguredResponse();

        const raw = await readBoundedText(request);
        if (!raw.ok) {
          return Response.json({ ok: false, error: raw.error }, { status: raw.status, headers: API_SECURITY_HEADERS });
        }

        let body;
        try {
          body = JSON.parse(raw.text);
        } catch {
          return Response.json({ ok: false, error: "Invalid JSON" }, { status: 400, headers: API_SECURITY_HEADERS });
        }
        if (!body || typeof body !== "object" || Array.isArray(body)) {
          return Response.json({ ok: false, error: "Invalid JSON object" }, { status: 400, headers: API_SECURITY_HEADERS });
        }

        const ip = request.headers.get("CF-Connecting-IP") || "unknown";
        const voteIpKey = `rl:vote:ip:${await hmacHex16(`vote:ip:${ip}`, secret)}`;
        const voteRate = await checkRateLimit(
          env,
          limiter,
          voteIpKey,
          VOTE_IP_LIMIT.max,
          VOTE_IP_LIMIT.windowSec,
          nowSec
        );
        if (!voteRate.allowed) {
          return Response.json(
            { ok: false, error: "Too many vote requests. Please try again later." },
            {
              status: 429,
              headers: { ...API_SECURITY_HEADERS, "Retry-After": String(voteRate.retryAfterSec) }
            }
          );
        }

        const itemId = typeof body.item_id === "string" ? body.item_id.trim() : "";
        if (hasControlChars(body.item_id) || !/^[A-Za-z0-9_-]{1,120}$/.test(itemId)) {
          return Response.json({ ok: false, error: "Invalid item_id" }, { status: 400, headers: API_SECURITY_HEADERS });
        }
        if (body.vote !== "signal" && body.vote !== "noise") {
          return Response.json({ ok: false, error: "Invalid vote value" }, { status: 400, headers: API_SECURITY_HEADERS });
        }
        const vote = body.vote;
        const voterHash = await hmacHex16(`ahbar:vote:v1:${ip}|${itemId}`, secret);

        if (env.DB) {
          await env.DB.prepare(
            `INSERT INTO item_votes (item_id, vote, voter_hash)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(item_id, voter_hash) DO UPDATE SET vote = excluded.vote`
          )
            .bind(itemId, vote, voterHash)
            .run();
        }
        return Response.json({ ok: true, item_id: itemId, vote }, { headers: API_SECURITY_HEADERS });
      }

      // 5. GET /feed/custom (Dynamic user-filtered Atom 1.0 feed)
      if (request.method === "GET" && url.pathname === "/feed/custom") {
        const rawArea = url.searchParams.get("area");
        const areaFilter = rawArea && ALLOWED_AREA_SET.has(rawArea) ? rawArea : null;
        const rawTag = url.searchParams.get("tag");
        const tagFilter = rawTag ? rawTag.slice(0, 200) : null;
        const parsedScore = parseFloat(url.searchParams.get("min_score") || "0");
        const minScore = Number.isFinite(parsedScore) && parsedScore > 0 ? parsedScore : 0;
        const lang = url.searchParams.get("lang") === "tr" ? "tr" : "en";

        const dataUrl = `https://latifkedi.github.io/ahbar/data/latest.${lang}.json`;
        let issueData;
        try {
          const resp = await fetch(dataUrl, { cf: { cacheTtl: 300, cacheEverything: true } });
          if (!resp.ok) throw new Error("Failed to fetch latest issue data");
          issueData = await resp.json();
        } catch {
          return new Response(
            `<?xml version="1.0" encoding="utf-8"?><feed xmlns="http://www.w3.org/2005/Atom"><title>Ahbar Error</title></feed>`,
            {
              status: 502,
              headers: { "Content-Type": "application/atom+xml; charset=utf-8", ...CORS_HEADERS }
            }
          );
        }

        let items = Array.isArray(issueData.items) ? issueData.items : [];
        if (areaFilter) {
          items = items.filter((i) => i.area === areaFilter);
        }
        if (tagFilter) {
          const tags = tagFilter
            .split(",")
            .map((t) => t.trim().toLowerCase())
            .filter(Boolean);
          if (tags.length > 0) {
            items = items.filter((i) => (i.tags || []).some((t) => tags.includes(String(t).toLowerCase())));
          }
        }
        if (minScore > 0) {
          items = items.filter((i) => (i.metrics?.final_score || 0) >= minScore);
        }

        const feedId = `tag:latifkedi.github.io,2026:ahbar:custom:${encodeURIComponent(url.search)}`;
        const feedTitle = `Ahbar — Custom Filtered Feed (${areaFilter || "All"} / ${tagFilter || "All Tags"})`;
        const updated = typeof issueData.generated_at === "string" ? issueData.generated_at : new Date().toISOString();

        let entriesXml = "";
        for (const item of items) {
          const title = lang === "tr" && item.headline_tr ? item.headline_tr : item.headline;
          const summary = lang === "tr" && item.summary_tr ? item.summary_tr : item.summary;
          const safeId = escapeXml(item.id || "");
          const fallbackUrl = `https://latifkedi.github.io/ahbar/?item=${encodeURIComponent(String(item.id || ""))}`;
          const itemUrl = sanitizeHttpUrl(item.url, fallbackUrl);
          entriesXml += `  <entry>\n    <title>${escapeXml(title)}</title>\n    <link href="${escapeXml(itemUrl)}"/>\n    <id>tag:latifkedi.github.io,2026:ahbar:item:${safeId}</id>\n    <updated>${escapeXml(updated)}</updated>\n    <summary>${escapeXml(summary)}</summary>\n    <author><name>${escapeXml(item.source_name || "Ahbar")}</name></author>\n    <category term="${escapeXml(item.area)}"/>\n  </entry>\n`;
        }

        const atomXml = `<?xml version="1.0" encoding="utf-8"?>\n<feed xmlns="http://www.w3.org/2005/Atom">\n  <title>${escapeXml(feedTitle)}</title>\n  <link href="https://latifkedi.github.io/ahbar"/>\n  <link rel="self" href="${escapeXml(url.href)}"/>\n  <id>${escapeXml(feedId)}</id>\n  <updated>${escapeXml(updated)}</updated>\n  <author><name>Ahbar Autonomous Synthesizer</name></author>\n${entriesXml}</feed>`;

        return new Response(atomXml, {
          headers: {
            "Content-Type": "application/atom+xml; charset=utf-8",
            "Cache-Control": "public, max-age=300, s-maxage=300",
            ...CORS_HEADERS
          }
        });
      }

      // 6. GET /api/subscribers (Verified subscribers for daily dispatch — strict constant-time Bearer auth)
      if (request.method === "GET" && url.pathname === "/api/subscribers") {
        const secret = resolveHmacSecret(env);
        if (!secret) return misconfiguredResponse();

        const authHeader = request.headers.get("Authorization") || "";
        if (!verifyBearerToken(authHeader, secret)) {
          return Response.json({ ok: false, error: "Unauthorized" }, { status: 401, headers: API_SECURITY_HEADERS });
        }
        if (!env.DB) {
          return Response.json({ ok: true, subscribers: [] }, { headers: API_SECURITY_HEADERS });
        }
        const { results } = await env.DB.prepare(
          "SELECT email, mode, density, frequency, content_filter, areas_json, tags_json, lang, verified FROM subscribers WHERE verified = 1"
        ).all();
        return Response.json({ ok: true, subscribers: results || [] }, { headers: API_SECURITY_HEADERS });
      }

      // 7. GET /api/subscribers/pending (Unverified double opt-in subscribers for confirmation dispatch)
      if (request.method === "GET" && url.pathname === "/api/subscribers/pending") {
        const secret = resolveHmacSecret(env);
        if (!secret) return misconfiguredResponse();

        const authHeader = request.headers.get("Authorization") || "";
        if (!verifyBearerToken(authHeader, secret)) {
          return Response.json({ ok: false, error: "Unauthorized" }, { status: 401, headers: API_SECURITY_HEADERS });
        }
        if (!env.DB) {
          return Response.json({ ok: true, pending: [] }, { headers: API_SECURITY_HEADERS });
        }
        const { results } = await env.DB.prepare(
          "SELECT email, created_at, updated_at FROM subscribers WHERE verified = 0"
        ).all();
        return Response.json({ ok: true, pending: results || [] }, { headers: API_SECURITY_HEADERS });
      }

      return Response.json({ service: "ahbar-edge-api", status: "ok" }, { headers: CORS_HEADERS });
    }
  };
}

export default createWorkerHandler();
