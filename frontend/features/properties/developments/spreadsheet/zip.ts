import { limits, SpreadsheetError, type Check } from "./table";

type Bytes = Uint8Array<ArrayBuffer>;
type Entry = { isPacked: boolean; size: number; start: number };

const endOfZip = 0x06054b50;
const directoryEntry = 0x02014b50;
const localEntry = 0x04034b50;

function findEnd(view: DataView) {
  const first = Math.max(0, view.byteLength - 22 - 0xffff);
  for (let at = view.byteLength - 22; at >= first; at--) if (view.getUint32(at, true) === endOfZip) return at;
  throw new SpreadsheetError("damaged");
}

function readDirectory(bytes: Bytes, view: DataView) {
  const end = findEnd(view);
  const count = view.getUint16(end + 10, true);
  if (count > limits.entries) throw new SpreadsheetError("large");
  const entries = new Map<string, Entry>();
  let at = view.getUint32(end + 16, true);
  for (let index = 0; index < count; index++) {
    if (view.getUint32(at, true) !== directoryEntry) throw new SpreadsheetError("damaged");
    if (view.getUint16(at + 8, true) & 1) throw new SpreadsheetError("locked");
    const method = view.getUint16(at + 10, true);
    const nameLength = view.getUint16(at + 28, true);
    // The names of a package are the same in upper and lower case.
    const name = new TextDecoder().decode(bytes.subarray(at + 46, at + 46 + nameLength)).toLowerCase();
    if (entries.has(name) || (method !== 0 && method !== 8)) throw new SpreadsheetError("damaged");
    entries.set(name, { isPacked: method === 8, size: view.getUint32(at + 20, true), start: view.getUint32(at + 42, true) });
    at += 46 + nameLength + view.getUint16(at + 30, true) + view.getUint16(at + 32, true);
  }
  return entries;
}

async function unpack(packed: Bytes, most: number, check: Check) {
  const { readable, writable } = new DecompressionStream("deflate-raw");
  const writer = writable.getWriter();
  // A damaged part fails in the reading below too: here it would only be a failure that nobody heard.
  writer.write(packed).catch(() => {});
  writer.close().catch(() => {});
  const reader = readable.getReader();
  const chunks: Uint8Array[] = [];
  let size = 0;
  try {
    for (;;) {
      check();
      const { done, value } = await reader.read();
      if (done) break;
      size += value.byteLength;
      if (size > most) throw new SpreadsheetError("large");
      chunks.push(value);
    }
  } catch (error) {
    reader.cancel().catch(() => {});
    throw error;
  }
  const whole = new Uint8Array(size);
  let at = 0;
  for (const chunk of chunks) {
    whole.set(chunk, at);
    at += chunk.byteLength;
  }
  return whole;
}

export type Zip = { names: string[]; read: (name: string) => Promise<Uint8Array | undefined> };

/** Only what is asked for is unpacked, and never past the limits. What goes out of the bytes throws a RangeError. */
export function openZip(bytes: Bytes, check: Check): Zip {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const entries = readDirectory(bytes, view);
  let left: number = limits.allParts;
  return {
    names: [...entries.keys()],
    async read(name) {
      const entry = entries.get(name.toLowerCase());
      if (!entry) return undefined;
      const { isPacked, size, start } = entry;
      if (view.getUint32(start, true) !== localEntry) throw new SpreadsheetError("damaged");
      const from = start + 30 + view.getUint16(start + 26, true) + view.getUint16(start + 28, true);
      if (from + size > bytes.byteLength) throw new SpreadsheetError("damaged");
      const stored = bytes.subarray(from, from + size);
      const part = isPacked ? await unpack(stored, Math.min(limits.part, left), check) : stored;
      left -= part.byteLength;
      return part;
    },
  };
}
