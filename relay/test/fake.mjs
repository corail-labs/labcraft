// A GitHub that is none, and the relay before it, both on this computer: for the tests, and to try `Send` by hand
// (`node relay/test/fake.mjs`, README.md).
import { createServer } from "node:http";
import { pathToFileURL } from "node:url";
import relay from "../worker.mjs";

const REPOSITORY = "someone/reports";

const listen = (server, port = 0) => new Promise((done) => server.listen(port, "127.0.0.1", () => done(server.address().port)));

const bodyOf = async (request) => {
  const chunks = [];
  for await (const chunk of request) chunks.push(chunk);
  return Buffer.concat(chunks);
};

/** Takes what the relay writes in `taken`. `answers(taken)`: a status in place of 201, or "never". */
export async function fakeGitHub(answers = () => 201) {
  const taken = [];
  const server = createServer(async (request, response) => {
    const { method, url, headers } = request;
    taken.push({ method, url, key: headers.authorization, agent: headers["user-agent"], body: JSON.parse(await bodyOf(request)) });
    const status = answers(taken);
    if (status === "never") return;
    const path = url.split("/contents/")[1];
    response.writeHead(status, { "Content-Type": "application/json" });
    response.end(JSON.stringify(status === 201 ? { content: path && { html_url: `https://github.com/${REPOSITORY}/blob/main/${path}` } } : { message: "a secret of GitHub" }));
  });
  const port = await listen(server);
  return { taken, address: `http://127.0.0.1:${port}`, close: () => (server.closeAllConnections(), server.close()) };
}

/** What the Worker is given, with counters that say yes. */
export const environment = (github, more = {}) => ({
  GITHUB_KEY: "a-test-key",
  REPOSITORY,
  GITHUB_API: github.address,
  EACH_SENDER: { limit: async () => ({ success: true }) },
  EVERYONE: { limit: async () => ({ success: true }) },
  ...more,
});

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const port = Number(process.argv[2] ?? 8698);
  // `node fake.mjs PORT 401`: a GitHub that refuses, as with a key that expired.
  const github = await fakeGitHub(() => Number(process.argv[3] ?? 201));
  const env = environment(github);
  await listen(
    createServer(async (request, response) => {
      const { method, url, headers } = request;
      const body = method === "POST" ? await bodyOf(request) : undefined;
      const before = github.taken.length;
      const { status } = await relay.fetch(new Request(`http://127.0.0.1${url}`, { method, headers, body }), env);
      console.log(`\n${method} ${url}: ${status}`);
      for (const { method, url, body } of github.taken.slice(before)) {
        console.log(`  GitHub gets ${method} ${url}`);
        console.log(body.title ? `${body.title}\n${body.body}` : `  ${body.content.length} characters of base64`);
      }
      response.writeHead(status).end();
    }),
    port,
  );
  console.log(`The relay is at http://127.0.0.1:${port}/v1/report, before a GitHub that is none.`);
}
