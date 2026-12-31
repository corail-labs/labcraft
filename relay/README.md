# The relay of `Send`

`Send`, in the form `Report a bug` of LabCraft ([ide.md](../docs/ide.md), 2, "A report"), needs no account: this small program
takes the report and writes it in a private repository of the project. The key that writes there stays in the relay, and LabCraft
holds none.

It is one file of JavaScript with no dependency, [worker.mjs](worker.mjs), on Cloudflare Workers; it is no part of the workspace of
Rust, and no release of LabCraft holds it.

## What it does

One request, `POST /v1/report`, of type `application/vnd.labcraft.report`, of at most 3,500,000 bytes:

- a first line of JSON, `{"text": "…"}`: the report, its title on its first line, at most 150,000 characters;
- then, only when the user ticked the picture, a PNG in base64, on one line.

It writes the picture in the repository, then opens an issue with the text in a block of code, where `@name` and `#123` call and link
nothing. A text that the issue cannot hold whole is in a file too, which the issue links to. The names of the files are made by the
relay.

It answers with a status and nothing else:

| Status | Why |
|---|---|
| 201 | The report is in the repository |
| 400, 404, 405, 411, 415 | The request is no report |
| 413 | The request is too large |
| 429 | Too many reports in a minute, from one address or in all |
| 502 | GitHub refused, for example a key that expired, or did not take the picture: there is no issue |
| 504 | GitHub did not answer on the issue, which may be there |
| 503 | The relay has no key, or no limit |

**What it keeps:** nothing. The address of the sender is the key of a counter of a minute, which Cloudflare holds, and is written
nowhere; the relay logs nothing. Cloudflare and GitHub see what passes through them, as any host does.

**What it does not stop:** the limits are of a minute, and no more is counted. Someone who insists can use up what GitHub takes in an
hour, and `Send` then refuses for a while; or fill the private repository. The two other ways of the form remain, and a maintainer can
turn the relay off on Cloudflare. A picture whose issue GitHub refuses stays in the repository, with no issue.

## Trying it

With Node.js 22 or later, and no network:

```sh
node --test relay/test/worker.test.mjs
node relay/test/fake.mjs            # the relay on 127.0.0.1:8698, before a GitHub that is none
node relay/test/fake.mjs 8698 401   # the same, with a GitHub that refuses its key
```

## Putting it online

A maintainer does it by hand, from `main`: no workflow does, and Cloudflare is not linked to this repository, so that merging a pull
request changes nothing online.

1. In this folder, `npx wrangler deploy`, which asks to sign in to Cloudflare. [wrangler.toml](wrangler.toml) holds the name, the
   repository and the limits.
2. On GitHub, a fine-grained token for the private repository alone, with `Issues` and `Contents` in read and write, and nothing else.
3. On Cloudflare, `Workers & Pages`, `labcraft-reports`, `Settings`, `Variables and Secrets`: add the token as a **secret** named
   `GITHUB_KEY`. It is never written in a file, a message or a command.

When the token expires, `Send` says that the service does not take reports: make another, and put it in the place of the first.

The address, `https://labcraft-reports.corail-labs.workers.dev/v1/report`, does not change: each released version calls it for as long as
it is used. A change that such a version would not understand goes to another path.
