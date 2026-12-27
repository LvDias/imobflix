import { pastLimits } from "./past-limits";

// Memory limits, set in each worker before the library runs. Past any of these the worker ends, and the icon stays.
let bytes = 150_000_000;
let objects = 100_000;
let steps = 400_000;
let numbers = 3_000_000;
// A single drawing is made at once, and nothing ends it before that.
const inOneDrawing = 100_000;

const post = self.postMessage.bind(self);

function end(): never {
  post(pastLimits);
  self.close();
  throw new RangeError("Too much to draw");
}

const limited = <Kind extends new (...args: never[]) => object>(kind: Kind, take: (first: unknown) => boolean) =>
  new Proxy(kind, {
    construct: (real, args: ConstructorParameters<Kind>) => (take(args[0]) ? Reflect.construct(real, args) : end()),
  });

function countOf(value: unknown): number {
  if (Array.isArray(value)) return value.reduce<number>((sum, one) => sum + 1 + countOf(one), 0);
  const count = ArrayBuffer.isView(value) ? value.byteLength / 4 : 0;
  return count > inOneDrawing ? Infinity : count;
}

const sized = [
  ArrayBuffer, Uint8Array, Uint8ClampedArray, Int16Array, Uint16Array, Int32Array, Uint32Array, Float32Array, Float64Array,
];
for (const kind of sized) {
  const size = "BYTES_PER_ELEMENT" in kind ? kind.BYTES_PER_ELEMENT : 1;
  const take = (first: unknown) => typeof first !== "number" || (bytes -= first * size) >= 0;
  Object.assign(self, { [kind.name]: limited(kind, take) });
}

Object.assign(self, {
  // Every object of the file is one.
  Map: limited(Map, () => --objects >= 0),
  // What the browser decodes is not counted here. The library has its own decoders.
  DecompressionStream: undefined,
  ImageDecoder: undefined,
  postMessage(...message: Parameters<typeof post>) {
    const chunk = message[0]?.chunk;
    steps -= chunk?.fnArray?.length ?? 0;
    numbers -= countOf(chunk?.argsArray);
    return steps >= 0 && numbers >= 0 ? post(...message) : end();
  },
});
