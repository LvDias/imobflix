import { getDocument, GlobalWorkerOptions, PDFWorker } from "pdfjs-dist/legacy/build/pdf.mjs";
import { fitted, maxPoints } from "./fitted";
import { pastLimits } from "./past-limits";

/** The page only shows what the worker has drawn. If it cannot draw there, the library would draw here, where nothing ends it. */
class OnlyFrames {
  create(): never {
    throw new Error("Nothing is drawn in the page");
  }
  reset() {}
  destroy() {}
  getNoAlphaContext(canvas: HTMLCanvasElement) {
    const context = canvas.getContext("2d", { alpha: false, willReadFrequently: true });
    return { drawImage: (frame: ImageBitmap) => context?.drawImage(frame, 0, 0) };
  }
}

// The file comes from anybody. Nothing written in it runs: the library draws, and only runs scripts with a part that is not here.
// shortcut: a scan in CCITT, JPEG 2000 or JBIG2 is not drawn, and the icon stays. Its decoders would have to be served by us.
export async function drawPdf(file: File, canvas: HTMLCanvasElement, signal: AbortSignal) {
  const data = await file.arrayBuffer();
  signal.throwIfAborted();
  // One reads the file and the other draws it.
  const port = new Worker(new URL("./pdf-worker.ts", import.meta.url), { type: "module" });
  const drawer = new Worker(new URL("./pdf-drawer.ts", import.meta.url), { type: "module" });
  GlobalWorkerOptions.rendererPorts = [drawer];
  // A worker that was ended never answers: without this the wait, and the file with it, would stay.
  const stopped = new Promise<never>((_resolve, reject) => {
    signal.addEventListener("abort", () => reject(signal.reason), { once: true });
    for (const worker of [port, drawer]) {
      worker.addEventListener("message", ({ data }) => data === pastLimits && reject(new Error("Past the limits")));
    }
  });
  const loading = getDocument({
    data,
    worker: PDFWorker.create({ port }),
    // Better the icon than half a page.
    stopAtErrors: true,
    maxImageSize: maxPoints,
    useWasm: false,
    CanvasFactory: OnlyFrames,
    verbosity: 0,
  });
  const orStop = <Result>(wait: Promise<Result>) => Promise.race([wait, stopped]);
  try {
    const page = await orStop(loading.promise.then((document) => document.getPage(1)));
    const { width, height } = page.getViewport({ scale: 1 });
    const viewport = page.getViewport({ scale: fitted(width, height) });
    canvas.width = Math.ceil(viewport.width);
    canvas.height = Math.ceil(viewport.height);
    await orStop(page.render({ canvas, viewport }).promise);
    // An image that the library cannot read leaves its place empty, without an error.
    if ([...page.objs].some(([, image]) => image === null)) throw new Error("An image is missing");
    const points = canvas.getContext("2d")?.getImageData(0, 0, canvas.width, canvas.height).data;
    if (!points || points.every((value) => value === 255)) throw new Error("Nothing was drawn");
  } finally {
    // The fonts of the file only leave the page when the worker answers that it ended. One that is busy is not waited for.
    const end = () => {
      port.terminate();
      drawer.terminate();
    };
    if (signal.aborted) end();
    const late = setTimeout(end, 1_000);
    void loading
      .destroy()
      .catch(() => {})
      .finally(() => {
        clearTimeout(late);
        end();
      });
  }
}
