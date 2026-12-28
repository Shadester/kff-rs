import assert from "node:assert/strict";
import { test } from "node:test";
import worker from "./worker.js";

const item = (id, file) =>
  `<item><guid>https://csdb.dk/release/?id=${id}</guid><description><![CDATA[` +
  (file ? `<a href="https://csdb.dk/release/download.php?id=9" title="${file}">Download</a>` : "") +
  `]]></description></item>`;
const FILES = "https://csdb.dk/getinternalfile.php";
const feed =
  "<rss>" +
  item(1, `${FILES}/11/Lazy Elf %2B1D %5BShadow%5D (x).d64`) +
  item(2) +
  item(3, `${FILES}/33/vice.tar.gz`) +
  item(4, "https://example.com/demo.prg") +
  "</rss>";

const game = (price, tag = "commodore-64") => JSON.stringify({ id: 5, price, tags: [tag] });

/** The answer of the relay, with the given pages as the whole internet. */
async function ask(address, pages = {}, env = {}) {
  const seen = [];
  globalThis.fetch = async (url, options) => {
    seen.push([url, options.headers.Authorization]);
    const [status, body, headers] = pages[url] ?? (url.endsWith("latestreleases.php") ? [200, feed] : [404, ""]);
    return new Response(body, { status, headers });
  };
  const request = new Request(`https://relay.test/?url=${encodeURIComponent(address)}`);
  const response = await worker.fetch(request, env);
  return { status: response.status, name: response.headers.get("X-File-Name"), text: await response.text(), seen };
}

test("CSDb release from the feed", async () => {
  const file = `${FILES}/11/Lazy%20Elf%20%2B1D%20%5BShadow%5D%20(x).d64`;
  const got = await ask("https://csdb.dk/release/?id=1&rss", { [file]: [200, "disk"] });
  assert.equal(got.status, 200, got.text);
  assert.equal(got.text, "disk");
  assert.equal(decodeURIComponent(got.name), "Lazy Elf +1D [Shadow] (x).d64");
});

test("CSDb releases that cannot be had", async () => {
  for (const [id, why] of [[2, /no download/], [3, /no C64 file/], [4, /not on CSDb/], [99, /two weeks/]]) {
    const got = await ask(`https://csdb.dk/release/?id=${id}`);
    assert.equal(got.status, 404);
    assert.match(got.text, why);
  }
});

test("Pouët goes through CSDb", async () => {
  const got = await ask("https://www.pouet.net/prod.php?which=7", {
    "https://api.pouet.net/v1/prod/?id=7": [200, '{"prod":{"csdb":"2"}}'],
  });
  assert.match(got.text, /no download/);
});

test("other addresses are refused, without a request", async () => {
  for (const address of ["https://example.com/a.prg", `${FILES}/11/a.d64`, "https://itch.io/search",
    "https://evil.itch.io.example.com/game", "https://csdb.dk/release/?id=1x", "junk", ""]) {
    const got = await ask(address);
    assert.equal(got.status, 400, address);
    assert.deepEqual(got.seen, []);
  }
});

test("free C64 game on itch.io, and the key stays with the API", async () => {
  const got = await ask("https://a.itch.io/g", {
    "https://a.itch.io/g/data.json": [200, game("$0.00")],
    "https://api.itch.io/games/5/uploads": [200, JSON.stringify({ uploads: [
      { id: 1, filename: "g.zip" }, { id: 2, filename: "g.d64" }, { id: 3, filename: "g.txt" }] })],
    "https://api.itch.io/uploads/2/download": [302, "", { Location: "https://w.itch.zone/f" }],
    "https://w.itch.zone/f": [200, "disk"],
  }, { ITCH_API_KEY: "secret" });
  assert.equal(got.status, 200, got.text);
  assert.equal(got.name, "g.d64");
  assert.deepEqual(got.seen.at(-1), ["https://w.itch.zone/f", undefined]);
});

test("itch.io games that are not opened", async () => {
  for (const [data, why] of [[game("$4.99"), /costs money/], [game(null, "amiga"), /not a C64/]]) {
    const got = await ask("https://a.itch.io/g", { "https://a.itch.io/g/data.json": [200, data] },
      { ITCH_API_KEY: "secret" });
    assert.match(got.text, why);
    assert.equal(got.seen.length, 1);
  }
  const got = await ask("https://a.itch.io/g", {
    "https://a.itch.io/g/data.json": [200, game()],
    "https://api.itch.io/games/5/uploads": [200, '{"uploads":[{"id":2,"filename":"g.prg"}]}'],
    "https://api.itch.io/uploads/2/download": [302, "", { Location: "https://elsewhere.example/f" }],
  }, { ITCH_API_KEY: "secret" });
  assert.match(got.text, /elsewhere\.example/);
});

test("an itch.io game that has moved", async () => {
  const to = "https://b.itch.io/g/data.json";
  const got = await ask("https://a.itch.io/g", {
    "https://a.itch.io/g/data.json": [302, "", { Location: to }],
    [to]: [200, game("$4.99")],
  });
  assert.match(got.text, /costs money/);
});

test("screenshots", async () => {
  const shot = async (address, pages) => {
    globalThis.fetch = async (url) => {
      const [status, body] = pages[url] ?? [404, ""];
      return new Response(body, { status });
    };
    const response = await worker.fetch(new Request(`https://relay.test/?image=${encodeURIComponent(address)}`), {});
    return response.headers.get("Location") ?? response.headers.get("Content-Type");
  };
  const gif = "https://csdb.dk/gfx/releases/266000/266308.gif";
  assert.equal(await shot("https://csdb.dk/release/?id=266308", { [gif]: [200, ""] }), gif);
  const cover = "https://img.itch.zone/a.png";
  assert.equal(await shot("https://a.itch.io/g", { "https://a.itch.io/g/data.json": [200, JSON.stringify({ cover_image: cover })] }), cover);
  const elsewhere = { "https://api.pouet.net/v1/prod/?id=7": [200, '{"prod":{"screenshot":"https://example.com/x.png"}}'] };
  assert.equal(await shot("https://www.pouet.net/prod.php?which=7", elsewhere), "image/gif");
  assert.equal(await shot("https://example.com/", {}), "image/gif");
});

test("too large a file, and too many requests", async () => {
  const file = `${FILES}/11/Lazy%20Elf%20%2B1D%20%5BShadow%5D%20(x).d64`;
  const large = await ask("https://csdb.dk/release/?id=1", { [file]: [200, new Uint8Array((16 << 20) + 1)] });
  assert.equal(large.status, 413);
  const limited = await ask("https://csdb.dk/release/?id=1", {}, { LIMIT: { limit: async () => ({ success: false }) } });
  assert.equal(limited.status, 429);
});
