// The relay against a GitHub that is none: `node --test relay/test/worker.test.mjs`. What is expected is written by hand from README.md.
import assert from "node:assert/strict";
import { test } from "node:test";
import relay from "../worker.mjs";
import { environment, fakeGitHub } from "./fake.mjs";

// README.md, "What it does", and the size of an issue.
const TYPE = "application/vnd.labcraft.report";
const MAX_BODY = 3_500_000;
const MAX_TEXT = 150_000;
const MAX_SHOWN = 60_000;

const TEXT = "[Bug] A wire moves\n\nI moved it.\n\nLabCraft 0.9.0\nWindows 11";
// The signature of a PNG and the start of its first part, by hand: 89 50 4E 47 0D 0A 1A 0A, 00 00 00 0D, `IHDR`, then two zeros.
const PNG = Buffer.from("89504e470d0a1a0a0000000d494844520000", "hex").toString("base64");

/** A request: a body as it is, or a line of JSON, then `picture` when it is given. */
function post(body, { headers = {}, method = "POST", path = "/v1/report", picture = "" } = {}) {
  const text = typeof body === "string" ? body : `${JSON.stringify(body)}\n${picture}`;
  const all = { "Content-Type": TYPE, "Content-Length": String(Buffer.byteLength(text)), "CF-Connecting-IP": "203.0.113.7", ...headers };
  for (const name of Object.keys(all)) if (all[name] === null) delete all[name];
  return new Request(`https://relay.test${path}`, { method, headers: all, body: method === "GET" ? undefined : text });
}

async function sent(t, request, { answers, env } = {}) {
  const github = await fakeGitHub(answers);
  t.after(github.close);
  const response = await relay.fetch(request, environment(github, env));
  assert.equal(await response.text(), "", "an answer is a status alone");
  return { status: response.status, taken: github.taken };
}

test("a report becomes an issue, its text in a block of code", async (t) => {
  const { status, taken } = await sent(t, post({ text: TEXT }));
  assert.equal(status, 201);
  assert.deepEqual(taken, [
    {
      method: "POST",
      url: "/repos/someone/reports/issues",
      key: "Bearer a-test-key",
      agent: "labcraft-reports",
      body: { title: "[Bug] A wire moves", body: `\`\`\`\`\`\`\`\`\`\`text\n${TEXT}\n\`\`\`\`\`\`\`\`\`\`` },
    },
  ]);
});

test("a picture is written first, under a name of the relay", async (t) => {
  const { status, taken } = await sent(t, post({ text: TEXT }, { picture: PNG }));
  assert.equal(status, 201);
  assert.deepEqual(taken.map(({ method }) => method), ["PUT", "POST"]);
  assert.match(taken[0].url, /^\/repos\/someone\/reports\/contents\/reports\/\d{4}-\d\d-\d\d-[0-9a-f-]{36}\/window\.png$/);
  assert.equal(taken[0].body.content, PNG);
  const path = taken[0].url.split("/contents/")[1];
  assert.ok(taken[1].body.body.startsWith(`![The window](https://github.com/someone/reports/blob/main/${path}?raw=true)\n\n`));
});

test("a text calls no one, links nothing and leaves its block nowhere", async (t) => {
  const hostile = "[Bug] @someone #123\r\n\n``````````\n@someone #123 <img src=x>\n" + "`".repeat(40);
  const { taken } = await sent(t, post({ text: hostile }));
  const [file, issue] = taken.map(({ body }) => body);
  assert.equal(issue.title, "[Bug] @\u200bsomeone #\u200b123");
  const block = issue.body.slice(issue.body.indexOf("``````````text\n"));
  assert.equal(block.match(/`{10,}/g).length, 2, "the two ends of the block alone");
  assert.ok(block.endsWith("\n``````````"));
  assert.equal(Buffer.from(file.content, "base64").toString(), hostile.replace("\r", ""), "whole in the file");
});

test("a long text is whole in a file, and its start in the issue", async (t) => {
  const long = `[Bug] Long\n${"é".repeat(MAX_SHOWN)}`;
  const { status, taken } = await sent(t, post({ text: long }));
  assert.equal(status, 201);
  assert.match(taken[0].url, /\/report\.txt$/);
  assert.equal(Buffer.from(taken[0].body.content, "base64").toString(), long);
  assert.ok(taken[1].body.body.length < 65_536 && taken[1].body.body.startsWith("[The whole report](https://github.com/someone/reports/"));
});

test("a title fits in the 256 characters of GitHub", async (t) => {
  const titleOf = async (text) => (await sent(t, post({ text }))).taken[0].body.title;
  assert.equal(await titleOf("a".repeat(300)), "a".repeat(200));
  assert.equal(await titleOf("#".repeat(200)), "#\u200b".repeat(125));
});

test("what is no report writes nothing", async (t) => {
  const jpeg = Buffer.from("ffd8ffe000104a46494600010100000100010000", "hex").toString("base64");
  const cases = [
    ["{", 400],
    ["null", 400],
    ["[]", 400],
    [{}, 400],
    [{ text: 1 }, 400],
    [{ text: " \n\0 " }, 400],
    [{ text: "a".repeat(MAX_TEXT + 1) }, 400],
    [{ text: TEXT, machine: "a name" }, 400],
    ["", 400],
    [{ text: TEXT }, 400, { picture: jpeg }],
    [{ text: TEXT }, 400, { picture: "not base64 at all, but long" }],
    [{ text: TEXT }, 400, { picture: `${PNG}","branch":"other` }],
    [{ text: TEXT }, 400, { picture: `\n${PNG}` }],
    [{ text: TEXT }, 413, { headers: { "Content-Length": String(MAX_BODY + 1) } }],
    [{ text: "a" + " ".repeat(MAX_BODY) }, 413, { headers: { "Content-Length": "10" } }],
    [{ text: TEXT }, 411, { headers: { "Content-Length": null } }],
    [{ text: TEXT }, 415, { headers: { "Content-Type": "application/json" } }],
    [{ text: TEXT }, 404, { path: "/" }],
    [{ text: TEXT }, 405, { method: "GET" }],
  ];
  for (const [body, expected, options] of cases) {
    const { status, taken } = await sent(t, post(body, options));
    assert.deepEqual([status, taken.length], [expected, 0], JSON.stringify(body).slice(0, 60));
  }
});

test("past a limit, or without its key or its limits, it takes nothing", async (t) => {
  const full = { limit: async () => ({ success: false }) };
  const cases = [
    [{ EACH_SENDER: full }, 429],
    [{ EVERYONE: full }, 429],
    [{ GITHUB_KEY: undefined }, 503],
    [{ EACH_SENDER: undefined }, 503],
    [{ EVERYONE: undefined }, 503],
  ];
  for (const [env, expected] of cases) {
    const { status, taken } = await sent(t, post({ text: TEXT }), { env });
    assert.deepEqual([status, taken.length], [expected, 0], Object.keys(env)[0]);
  }
});

test("the address of a sender goes to its counter alone", async (t) => {
  const keys = [];
  const env = { EACH_SENDER: { limit: async ({ key }) => (keys.push(key), { success: true }) } };
  const { taken } = await sent(t, post({ text: TEXT }), { env });
  assert.deepEqual(keys, ["203.0.113.7"]);
  assert.ok(!JSON.stringify(taken).includes("203.0.113.7"));
});

test("an IPv6 sender is its network of 64 bits", async (t) => {
  const keys = [];
  const env = { EACH_SENDER: { limit: async ({ key }) => (keys.push(key), { success: true }) } };
  // By hand: the first four groups of 16 bits, `::` standing for the zeros that are missing.
  const cases = [
    ["203.0.113.7", "203.0.113.7"],
    ["2001:db8:1:2:3:4:5:6", "2001:db8:1:2"],
    ["2001:db8:1:2::6", "2001:db8:1:2"],
    ["2001:db8::6", "2001:db8:0:0"],
    ["::1", "0:0:0:0"],
    ["2001:db8::", "2001:db8:0:0"],
  ];
  for (const [address] of cases) await sent(t, post({ text: TEXT }, { headers: { "CF-Connecting-IP": address } }), { env });
  assert.deepEqual(keys, cases.map(([, network]) => network));
});

test("what is no report takes no place of one", async (t) => {
  let counted = 0;
  const env = { EVERYONE: { limit: async () => (counted++, { success: true }) } };
  await sent(t, post("{"), { env });
  assert.equal(counted, 0);
  await sent(t, post({ text: TEXT }), { env });
  assert.equal(counted, 1);
});

test("a GitHub that refuses says that there is no issue, and nothing else", async (t) => {
  for (const refusal of [401, 403, 404, 422, 302]) {
    assert.equal((await sent(t, post({ text: TEXT }), { answers: () => refusal })).status, 502, String(refusal));
  }
  for (const failure of [500, 502, 503]) {
    assert.equal((await sent(t, post({ text: TEXT }), { answers: () => failure })).status, 504, "the issue may be there");
    assert.equal((await sent(t, post({ text: TEXT }, { picture: PNG }), { answers: () => failure })).status, 502, "no picture, no issue");
  }
  const { status, taken } = await sent(t, post({ text: TEXT }, { picture: PNG }), { answers: () => 403 });
  assert.deepEqual([status, taken.length], [502, 1], "no issue without its picture");
  const second = await sent(t, post({ text: TEXT }, { picture: PNG }), { answers: (taken) => (taken.length === 1 ? 201 : 403) });
  assert.equal(second.status, 502);
});

test("a picture written at the same moment as another is written again", async (t) => {
  const once = await sent(t, post({ text: TEXT }, { picture: PNG }), { answers: (taken) => (taken.length === 1 ? 409 : 201) });
  assert.deepEqual([once.status, once.taken.map(({ method }) => method)], [201, ["PUT", "PUT", "POST"]]);
  assert.equal(once.taken[0].url, once.taken[1].url);
  const always = await sent(t, post({ text: TEXT }, { picture: PNG }), { answers: () => 409 });
  assert.deepEqual([always.status, always.taken.length], [502, 4]);
});

test("a GitHub that takes the issue and never answers leaves a doubt", async (t) => {
  const timeout = AbortSignal.timeout;
  t.mock.method(AbortSignal, "timeout", () => timeout.call(AbortSignal, 300));
  const { status, taken } = await sent(t, post({ text: TEXT }), { answers: () => "never" });
  assert.deepEqual([status, taken.length], [504, 1]);
});
