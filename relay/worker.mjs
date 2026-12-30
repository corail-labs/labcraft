// The relay of `Send` (docs/ide.md 2, "A report"): it takes a report from the window of LabCraft and writes it in a private
// repository of the project, so that whoever reports needs no account. It keeps nothing, logs nothing, and says no more than a status.
// README.md says how it is put online, and what each status means. It exports its handler alone: Cloudflare takes any other export for one.
import { Buffer } from "node:buffer";

/** What a request is: a line of JSON, `{"text": …}`, then the picture in base64, when there is one. */
const TYPE = "application/vnd.labcraft.report";
/** The largest request: a picture of 2 MiB in base64, and the text. The app refuses a larger picture itself. */
const MAX_BODY = 3_500_000;
/** The most characters of a text: more than the form of LabCraft can hold. */
const MAX_TEXT = 150_000;
/** An issue of GitHub holds 65,536 characters: past this many, the whole text is in a file beside it. */
const MAX_SHOWN = 60_000;
/** A title on GitHub holds 256 characters. */
const MAX_TITLE = 200;
const MAX_TITLE_WRITTEN = 250;
/** How long GitHub has for each request, in milliseconds. */
const PATIENCE = 15_000;
/** How many times a file is written, when another one is at the same moment. */
const TRIES = 4;
/** The first bytes of a PNG, then the length and the name of its first part. */
const PNG = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52];
const FENCE = "``````````";

const answer = (status) => new Response(null, { status, headers: { "Cache-Control": "no-store" } });

/** GitHub said no: nothing was written. Never says why: the answer of GitHub stays here. */
class Refused extends Error {
  constructor(status) {
    super();
    this.status = status;
  }
}
/** The picture or the whole text was not written, for any reason: there is no issue. */
class NoIssue extends Error {}

export default {
  async fetch(request, env) {
    if (new URL(request.url).pathname !== "/v1/report") return answer(404);
    if (request.method !== "POST") return answer(405);
    // A page of another site cannot send this type without asking first, and nothing here says yes.
    if (request.headers.get("Content-Type") !== TYPE) return answer(415);
    const length = request.headers.get("Content-Length");
    if (!/^\d+$/.test(length ?? "")) return answer(411);
    if (Number(length) > MAX_BODY) return answer(413);
    // Without its key or its limits it takes nothing, rather than everything.
    if (!env.GITHUB_KEY || !env.REPOSITORY || !env.EACH_SENDER || !env.EVERYONE) return answer(503);
    // The address is the key of a counter of a minute, and goes nowhere else.
    const sender = networkOf(request.headers.get("CF-Connecting-IP") ?? "unknown");
    if (!(await env.EACH_SENDER.limit({ key: sender })).success) return answer(429);

    const body = Buffer.from(await request.arrayBuffer());
    if (body.length > MAX_BODY) return answer(413);
    const report = read(body);
    if (!report) return answer(400);
    // After the rest: what is no report takes no place of one.
    if (!(await env.EVERYONE.limit({ key: "everyone" })).success) return answer(429);
    try {
      await write(report, env);
      return answer(201);
    } catch (error) {
      // With no answer on the issue, it may be there: whoever sends it again must know.
      return answer(error instanceof Refused || error instanceof NoIssue ? 502 : 504);
    }
  },
};

/** An address, or the network of an IPv6 one, its first 64 bits: one sender has all the addresses in it. */
function networkOf(address) {
  if (!address.includes(":")) return address;
  const [start, end] = address.split("::");
  const groups = start === "" ? [] : start.split(":");
  if (end !== undefined) while (groups.length < 8 - (end === "" ? 0 : end.split(":").length)) groups.push("0");
  return groups.slice(0, 4).join(":");
}

/**
 * The report of a request, or null when it is none: `text`, and maybe `picture`, the bytes of its base64. They never become a text:
 * Cloudflare gives a request 10 ms of computing, which a large picture read and written again as JSON would pass.
 */
function read(body) {
  const end = body.indexOf("\n");
  const picture = end < 0 || end === body.length - 1 ? undefined : body.subarray(end + 1);
  let fields;
  try {
    fields = JSON.parse(body.toString("utf8", 0, end < 0 ? body.length : end));
  } catch {
    return null;
  }
  if (fields === null || typeof fields !== "object" || Object.keys(fields).join() !== "text") return null;
  const { text } = fields;
  if (typeof text !== "string" || text.length > MAX_TEXT) return null;
  const clean = text
    .toWellFormed()
    .replace(/\r\n?/g, "\n")
    .replace(/[\0-\x08\x0b-\x1f\x7f]/g, "")
    .trim();
  if (clean === "" || (picture !== undefined && !isPng(picture))) return null;
  return { text: clean, picture };
}

/** Whether these bytes of base64 start as a PNG does, and stay inside the text of JSON where they go. GitHub refuses the rest of what is no base64. */
function isPng(picture) {
  const start = Buffer.from(picture.toString("latin1", 0, 24), "base64");
  return PNG.every((byte, at) => start[at] === byte) && !picture.includes('"') && !picture.includes("\n");
}

/** Writes the picture, the whole text when an issue does not show it, then the issue, which links to them. */
async function write({ text, picture }, env) {
  // The names are made here: nothing of a report is in a path.
  const folder = `reports/${new Date().toISOString().slice(0, 10)}-${crypto.randomUUID()}`;
  const parts = [];
  if (picture !== undefined) {
    parts.push(`![The window](${await file(env, `${folder}/window.png`, picture)}?raw=true)`);
  }
  // Nothing in the text closes its block of code, where GitHub makes no link of `@name` nor of `#123`.
  const shown = text.replace(/`{10,}/g, "`````````…").slice(0, MAX_SHOWN).toWellFormed();
  if (shown !== text) {
    parts.push(`[The whole report](${await file(env, `${folder}/report.txt`, Buffer.from(Buffer.from(text).toString("base64")))})`);
  }
  parts.push(`${FENCE}text\n${shown}\n${FENCE}`);
  await github(env, "POST", "issues", JSON.stringify({ title: titleOf(text), body: parts.join("\n\n") }));
}

/** The first line, on which no one is called and nothing is linked: a space of no width follows each `@` and `#`. */
function titleOf(text) {
  const title = text.split("\n", 1)[0].slice(0, MAX_TITLE).replace(/[@#]/g, "$&\u200b");
  return title.slice(0, MAX_TITLE_WRITTEN).toWellFormed();
}

/** Writes a file of the repository, given as the bytes of its base64: its page. */
async function file(env, path, content) {
  const body = Buffer.concat([Buffer.from('{"message":"Add a report","content":"'), content, Buffer.from('"}')]);
  let written;
  for (let tries = 1; !written; tries++) {
    try {
      written = await github(env, "PUT", `contents/${path}`, body);
    } catch (error) {
      // Two reports at once: GitHub writes one file of a branch at a time, and answers 409 to the other.
      if (error.status !== 409 || tries === TRIES) throw new NoIssue();
      await new Promise((done) => setTimeout(done, tries * 200 + Math.random() * 300));
    }
  }
  const page = written.content?.html_url;
  if (typeof page !== "string" || !page.startsWith(`https://github.com/${env.REPOSITORY}/`)) throw new NoIssue();
  return page;
}

async function github(env, method, path, body) {
  const response = await fetch(`${env.GITHUB_API ?? "https://api.github.com"}/repos/${env.REPOSITORY}/${path}`, {
    method,
    headers: {
      Accept: "application/vnd.github+json",
      Authorization: `Bearer ${env.GITHUB_KEY}`,
      "Content-Type": "application/json",
      "User-Agent": "labcraft-reports",
      "X-GitHub-Api-Version": "2022-11-28",
    },
    body,
    redirect: "manual",
    signal: AbortSignal.timeout(PATIENCE),
  });
  if (response.status >= 300 && response.status < 500) throw new Refused(response.status);
  if (response.status !== 201) throw new Error("no answer of GitHub");
  return response.json();
}
