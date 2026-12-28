// Reads ZIP files with what the browser has. The data is untrusted.

const MAX_BYTES = 32 << 20; // unpacked, all files together
const MAX_ENTRIES = 1000;

async function inflate(packed, size) {
  const stream = new Blob([packed]).stream().pipeThrough(new DecompressionStream("deflate-raw"));
  const out = new Uint8Array(size);
  let at = 0;
  for await (const chunk of stream) {
    if (at + chunk.length > size) throw new Error("the ZIP file is damaged");
    out.set(chunk, at);
    at += chunk.length;
  }
  if (at !== size) throw new Error("the ZIP file is damaged");
  return out;
}

/** The files in the ZIP file `data` for which `wanted(name)` is true, as { name, data }. */
export async function unzip(data, wanted) {
  const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
  const u16 = (at) => view.getUint16(at, true);
  const u32 = (at) => view.getUint32(at, true);
  const check = (ok) => {
    if (!ok) throw new Error("the ZIP file is damaged");
  };
  // The directory is at the end, before a comment of at most 65535 bytes.
  let end = data.length - 22;
  while (end >= 0 && end >= data.length - 22 - 0xffff && u32(end) !== 0x06054b50) end--;
  check(end >= 0 && u32(end) === 0x06054b50);
  const count = u16(end + 10);
  let at = u32(end + 16);
  if (count > MAX_ENTRIES || at === 0xffffffff) throw new Error("the ZIP file is too large");

  const files = [];
  let total = 0;
  for (let i = 0; i < count; i++) {
    check(at + 46 <= end && u32(at) === 0x02014b50);
    const [flags, method, packed, size] = [u16(at + 8), u16(at + 10), u32(at + 20), u32(at + 24)];
    const nameLength = u16(at + 28);
    const local = u32(at + 42);
    const path = new TextDecoder().decode(data.subarray(at + 46, at + 46 + nameLength));
    at += 46 + nameLength + u16(at + 30) + u16(at + 32);

    const name = path.split(/[/\\]/).pop();
    // "__MACOSX" and "._" are what macOS adds.
    if (!name || name.startsWith("._") || path.startsWith("__MACOSX/") || !wanted(name)) continue;
    if (flags & 1) throw new Error("the ZIP file has a password");
    if (method !== 0 && method !== 8) throw new Error(`${name}: unknown compression`);
    total += size;
    if (total > MAX_BYTES) throw new Error("the ZIP file is too large");
    check(local + 30 <= data.length && u32(local) === 0x04034b50);
    const start = local + 30 + u16(local + 26) + u16(local + 28);
    check(start + packed <= data.length);
    const bytes = data.subarray(start, start + packed);
    check(method === 8 || packed === size);
    files.push({ name, data: method === 8 ? await inflate(bytes, size) : bytes.slice() });
  }
  return files;
}
