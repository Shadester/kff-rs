// Gets C64 files for the web page, which cannot read them itself: CSDb does not
// allow it, and itch.io needs a key. GET /?url=<address of a release> answers
// with the file, and its name in X-File-Name. GET /?image=<address> goes to the
// screenshot of the release, or gives an empty picture if it has none.
// Not an open proxy: it takes the addresses of releases only, never of files.

const PAGE = "https://www.shinynewthings.net";
// In this order, if a release has several files.
const TYPES = ["prg", "p00", "d64", "d71", "d81", "t64", "crt", "zip", "sid"];
const MAX_BYTES = 16 << 20;
const FEED = "https://csdb.dk/rss/latestreleases.php";
// Where itch.io keeps its files.
const ITCH_STORAGE = /(\.itch\.zone|\.itch\.io|\.r2\.cloudflarestorage\.com)$/;

class Refused extends Error {
  constructor(message, status = 404) {
    super(message);
    this.status = status;
  }
}

const type = (name) => TYPES.indexOf(name.slice(name.lastIndexOf(".") + 1).toLowerCase());

async function get(url, options = {}) {
  const response = await fetch(url, {
    signal: AbortSignal.timeout(20_000),
    redirect: "manual",
    ...options,
    headers: { "User-Agent": "kff-relay", ...options.headers },
  });
  if (response.status >= 400) {
    throw new Refused(`${new URL(url).hostname} answered ${response.status}`, 502);
  }
  return response;
}

async function getPage(url, options) {
  const response = await get(url, options);
  if (response.status !== 200) throw new Refused(`${new URL(url).hostname} moved the page`, 502);
  return response;
}

async function csdb(id) {
  // Release pages have a check against robots, so only the feed is used.
  const feed = await (await getPage(FEED, { cf: { cacheTtl: 3600, cacheEverything: true } })).text();
  const item = feed.split("<item>").find((i) => i.includes(`<guid>https://csdb.dk/release/?id=${id}</guid>`));
  if (!item) {
    throw new Refused("CSDb only lists the releases of about two weeks here, and this one is not among them");
  }
  const link = item.match(/title="(https?:\/\/[^"]+)"/)?.[1].replaceAll("&amp;", "&").replaceAll("&#39;", "'");
  if (!link) throw new Refused("this release has no download");
  const url = new URL(link);
  if (url.origin !== "https://csdb.dk" || !url.pathname.startsWith("/getinternalfile.php/")) {
    throw new Refused("the file of this release is not on CSDb");
  }
  let name = url.pathname.split("/").pop();
  try {
    name = decodeURIComponent(name);
  } catch {
    // A lone % stays as it is.
  }
  if (type(name) < 0) throw new Refused(`no C64 file here: ${name}`);
  return { name, response: await getPage(url.href) };
}

async function pouet(id) {
  const { prod } = await (await getPage(`https://api.pouet.net/v1/prod/?id=${id}`)).json();
  const release = String(prod?.csdb ?? "");
  if (!/^[1-9]\d*$/.test(release)) throw new Refused("Pouët has no CSDb release for this production");
  return csdb(release);
}

async function itchGame(page) {
  let data = await get(`${page}/data.json`);
  // A game that has moved to another user.
  const moved = data.headers.get("Location");
  if (moved && /^https:\/\/[a-z0-9_-]+\.itch\.io\/[\w-]+\/data\.json$/.test(moved)) data = await get(moved);
  if (data.status !== 200) throw new Refused("itch.io moved the page", 502);
  return data.json();
}

async function itch(page, key) {
  const game = await itchGame(page);
  if (!game.tags?.some((t) => t === "commodore-64" || t === "c64")) {
    throw new Refused("this is not a C64 game");
  }
  // The account of the key may own paid games. They are not for others.
  if (game.price && !/^\D*0([.,]00)?\D*$/.test(game.price)) throw new Refused("this game costs money");
  if (!key) throw new Refused("the relay has no itch.io key", 501);
  const auth = { headers: { Authorization: `Bearer ${key}` } };
  const list = await getPage(`https://api.itch.io/games/${Number(game.id)}/uploads`, auth);
  const uploads = (await list.json()).uploads;
  const file = (Array.isArray(uploads) ? uploads : [])
    .filter((u) => type(String(u.filename)) >= 0)
    .sort((a, b) => type(a.filename) - type(b.filename))[0];
  if (!file) throw new Refused("no C64 file here");
  let response = await get(`https://api.itch.io/uploads/${Number(file.id)}/download`, auth);
  // The key stays with the API: the storage gets the address only.
  for (let hops = 0; response.status >= 300 && hops < 3; hops++) {
    const next = new URL(response.headers.get("Location"), "https://api.itch.io");
    if (next.protocol !== "https:" || !ITCH_STORAGE.test(next.hostname)) {
      throw new Refused(`itch.io sent us to ${next.hostname}`, 502);
    }
    response = await get(next.href);
  }
  if (response.status !== 200) throw new Refused("itch.io did not give the file", 502);
  return { name: file.filename, response };
}

/** Which release `address` is: { csdb: id }, { pouet: id } or { itch: page }. */
function release(address) {
  let url;
  try {
    url = new URL(address);
  } catch {
    throw new Refused("not an address", 400);
  }
  const { hostname, pathname, searchParams } = url;
  const id = (name) => (/^[1-9]\d{0,8}$/.test(searchParams.get(name)) ? searchParams.get(name) : null);
  if (/^(www\.)?csdb\.dk$/.test(hostname) && /^\/release\/(index\.php)?$/.test(pathname) && id("id")) {
    return { csdb: id("id") };
  }
  if (/^(www\.)?pouet\.net$/.test(hostname) && pathname === "/prod.php" && id("which")) {
    return { pouet: id("which") };
  }
  const game = pathname.match(/^\/([\w-]+)\/?$/)?.[1];
  if (/^[a-z0-9_-]+\.itch\.io$/.test(hostname) && game) return { itch: `https://${hostname}/${game}` };
  throw new Refused("only releases on CSDb, Pouët and itch.io can be opened", 400);
}

/** The address of a screenshot, if the release has one. */
async function screenshot({ csdb, pouet, itch }) {
  if (csdb) {
    // Always this address, so it works for old releases too.
    const base = `https://csdb.dk/gfx/releases/${Math.floor(csdb / 1000) * 1000}/${csdb}.`;
    for (const ext of ["png", "gif", "jpg"]) {
      const found = await fetch(base + ext, { method: "HEAD", headers: { "User-Agent": "kff-relay" } });
      if (found.status === 200) return base + ext;
    }
    return null;
  }
  let image;
  if (pouet) {
    const { prod } = await (await getPage(`https://api.pouet.net/v1/prod/?id=${pouet}`)).json();
    image = prod?.screenshot;
  } else {
    const game = await itchGame(itch);
    image = game.screenshots?.[0] ?? game.cover_image;
  }
  const hosts = /^https:\/\/(content\.pouet\.net|img\.itch\.zone)\//;
  return hosts.test(image) ? image : null;
}

// One transparent dot, so a release without a screenshot shows nothing.
const EMPTY = Uint8Array.from(atob("R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7"), (c) => c.charCodeAt(0));

async function image(address) {
  let found = null;
  try {
    found = await screenshot(release(address));
  } catch (error) {
    if (!(error instanceof Refused)) console.error(error);
  }
  const headers = { "Cache-Control": "public, max-age=86400" };
  if (found) return new Response(null, { status: 302, headers: { ...headers, Location: found } });
  return new Response(EMPTY, { headers: { ...headers, "Content-Type": "image/gif" } });
}

async function read(response) {
  const tooLarge = new Refused("the file is too large", 413);
  if (Number(response.headers.get("Content-Length")) > MAX_BYTES) throw tooLarge;
  const chunks = [];
  let size = 0;
  for await (const chunk of response.body) {
    size += chunk.length;
    if (size > MAX_BYTES) throw tooLarge;
    chunks.push(chunk);
  }
  return new Blob(chunks);
}

export default {
  async fetch(request, env) {
    const origin = env.ORIGIN ?? PAGE;
    const cors = {
      "Access-Control-Allow-Origin": origin,
      "Access-Control-Expose-Headers": "X-File-Name",
      "X-Content-Type-Options": "nosniff",
    };
    try {
      if (request.method !== "GET") throw new Refused("GET only", 405);
      const params = new URL(request.url).searchParams;
      // Before the limit: a mail program asks for all of them at once.
      if (params.has("image")) return image(params.get("image"));
      const visitor = request.headers.get("CF-Connecting-IP") ?? "unknown";
      if (env.LIMIT && !(await env.LIMIT.limit({ key: visitor })).success) {
        throw new Refused("too many files at once; wait a minute", 429);
      }
      const found = release(params.get("url") ?? "");
      const { name, response } = found.csdb
        ? await csdb(found.csdb)
        : found.pouet
          ? await pouet(found.pouet)
          : await itch(found.itch, env.ITCH_API_KEY);
      return new Response(await read(response), {
        headers: {
          ...cors,
          "Content-Type": "application/octet-stream",
          "Content-Disposition": "attachment",
          "X-File-Name": encodeURIComponent(name),
        },
      });
    } catch (error) {
      if (!(error instanceof Refused)) console.error(error);
      const message = error instanceof Refused ? error.message : "the relay could not get the file";
      return new Response(message, { status: error.status ?? 502, headers: cors });
    }
  },
};
