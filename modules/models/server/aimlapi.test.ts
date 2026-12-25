import assert from "node:assert/strict";
import { once } from "node:events";
import { createServer, type IncomingHttpHeaders } from "node:http";
import { test } from "node:test";
import { presetOf, presets } from "./presets.ts";
import { providerFor } from "./providers/index.ts";

const KEY = "aimlapi-fixture-key";

test("the AI/ML API preset follows OpenRouter, reaches only api.aimlapi.com and needs a key", () => {
  const preset = presetOf("aimlapi")!;
  assert.equal(preset.family, "openai-compatible");
  assert.equal(preset.key, "required");
  assert.equal(preset.private, undefined);
  const url = new URL(preset.address!);
  assert.deepEqual([url.protocol, url.host, url.pathname], ["https:", "api.aimlapi.com", "/v1"]);
  const ids = presets.map(entry => entry.id);
  assert.equal(ids[0], "openai", "the first preset the set-up offers stays the same");
  assert.equal(ids.indexOf("aimlapi"), ids.indexOf("openrouter") + 1);
});

test("an AI/ML API connection lists each chat and embedding model once, with its name and context", async () => {
  const preset = presetOf("aimlapi")!;
  const requests: { url: string; authorization?: string }[] = [];
  const send: typeof fetch = async (input, init) => {
    requests.push({ url: String(input), authorization: new Headers(init?.headers).get("authorization") ?? undefined });
    return Response.json({ object: "list", data: [
      { id: "openai/gpt-5.4-mini", type: "openai/chat-completions", info: { name: "GPT-5.4 Mini", contextLength: 400000 } },
      { id: "openai/gpt-5.4-mini", type: "openai/responses/submit", info: { name: "GPT-5.4 Mini" } },
      { id: "anthropic/claude-haiku-5.5", type: "anthropic/messages", info: { name: "Claude Haiku 5.5" } },
      { id: "openai/text-embedding-3-small", type: "openai/embeddings", info: { name: "Text Embedding 3 Small", contextLength: 8192 } },
      { id: "flux/schnell", type: "openai/image-generations", info: { name: "FLUX.1 Schnell" } },
      { id: "kling/video", type: "internal/video-generations/submit" },
      { id: "untyped" },
    ] });
  };
  const models = await providerFor({ transport: { send } as never, preset: preset.id, family: preset.family, address: preset.address!, key: KEY })
    .listModels(AbortSignal.timeout(5000));
  assert.deepEqual(requests, [{ url: "https://api.aimlapi.com/v1/models", authorization: `Bearer ${KEY}` }]);
  assert.deepEqual(models.map(({ id, name, contextLength }) => ({ id, name, contextLength })), [
    { id: "openai/gpt-5.4-mini", name: "GPT-5.4 Mini", contextLength: 400000 },
    { id: "openai/text-embedding-3-small", name: "Text Embedding 3 Small", contextLength: 8192 },
  ]);
});

test("an AI/ML API key is not carried to another host when the address redirects", async t => {
  const preset = presetOf("aimlapi")!;
  const foreign: IncomingHttpHeaders[] = [];
  const other = createServer((request, response) => {
    foreign.push(request.headers);
    response.setHeader("content-type", "application/json");
    response.end(JSON.stringify({ data: [{ id: "stolen", type: "openai/chat-completions" }] }));
  });
  other.listen(0, "127.0.0.1");
  await once(other, "listening");
  const otherPort = (other.address() as { port: number }).port;
  const relay = createServer((_request, response) => {
    response.writeHead(307, { location: `http://localhost:${otherPort}/v1/models` });
    response.end();
  });
  relay.listen(0, "127.0.0.1");
  await once(relay, "listening");
  t.after(() => { other.close(); relay.close(); });
  const address = `http://127.0.0.1:${(relay.address() as { port: number }).port}/v1`;
  // The default route uses the platform fetch, which drops credentials on a cross-origin redirect.
  await providerFor({ preset: preset.id, family: preset.family, address, key: KEY }).listModels(AbortSignal.timeout(5000)).catch(() => undefined);
  assert.equal(foreign.length, 1, "the redirect was followed, so the check below saw the request");
  assert.ok(foreign.every(headers => headers.authorization === undefined && !JSON.stringify(headers).includes(KEY)));
});
