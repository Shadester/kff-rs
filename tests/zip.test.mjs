import assert from "node:assert/strict";
import { test } from "node:test";
import { crc32, deflateRawSync } from "node:zlib";
import { unzip } from "../web/zip.js";

/** A ZIP file of [name, text, deflated] entries. */
function zip(entries, { flags = 0, size } = {}) {
  const locals = [];
  const central = [];
  let offset = 0;
  for (const [name, text, deflated] of entries) {
    const data = Buffer.from(text);
    const packed = deflated ? deflateRawSync(data) : data;
    const head = (signature, length, at) => {
      const b = Buffer.alloc(length);
      b.writeUInt32LE(signature, 0);
      b.writeUInt16LE(flags, at);
      b.writeUInt16LE(deflated ? 8 : 0, at + 2);
      b.writeUInt32LE(crc32(data), at + 8);
      b.writeUInt32LE(packed.length, at + 12);
      b.writeUInt32LE(size ?? data.length, at + 16);
      b.writeUInt16LE(Buffer.byteLength(name), at + 20);
      return b;
    };
    const local = Buffer.concat([head(0x04034b50, 30, 6), Buffer.from(name), packed]);
    const entry = head(0x02014b50, 46, 8);
    entry.writeUInt32LE(offset, 42);
    central.push(entry, Buffer.from(name));
    locals.push(local);
    offset += local.length;
  }
  const directory = Buffer.concat(central);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(entries.length, 10);
  end.writeUInt32LE(directory.length, 12);
  end.writeUInt32LE(offset, 16);
  return new Uint8Array(Buffer.concat([...locals, directory, end]));
}

const all = () => true;
const text = (files) => files.map((f) => [f.name, Buffer.from(f.data).toString()]);

test("stored and deflated files, without folders", async () => {
  const data = zip([["dir/", ""], ["dir/a.prg", "stored"], ["b.d64", "deflated".repeat(100), true],
    ["__MACOSX/dir/a.prg", "x"], ["dir/._a.prg", "x"], ["readme.txt", "x"]]);
  const got = await unzip(data, (name) => !name.endsWith(".txt"));
  assert.deepEqual(text(got), [["a.prg", "stored"], ["b.d64", "deflated".repeat(100)]]);
});

test("damaged and unwanted ZIP files", async () => {
  const good = zip([["a.prg", "hello", true]]);
  await assert.rejects(unzip(good.slice(0, 20), all), /damaged/);
  await assert.rejects(unzip(good.slice(10), all), /damaged/);
  await assert.rejects(unzip(zip([["a.prg", "hello", true]], { size: 2 }), all), /damaged/);
  await assert.rejects(unzip(zip([["a.prg", "hello", true]], { size: 9 }), all), /damaged/);
  await assert.rejects(unzip(zip([["a.prg", "hi"]], { flags: 1 }), all), /password/);
  await assert.rejects(unzip(zip([["a.prg", "hi", true]], { size: 1 << 30 }), all), /too large/);
});
