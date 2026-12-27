import { getDocument, PDFWorker } from "pdfjs-dist/legacy/build/pdf.mjs";
import { fitted } from "./fitted";

// The file comes from anybody. Nothing written in it runs: the library draws, and only runs scripts with a part that is not here.
// shortcut: an image in JPEG 2000 or JBIG2 is not drawn, and the icon stays. Its decoders would have to be served by us.
export async function drawPdf(file: File, canvas: HTMLCanvasElement, signal: AbortSignal) {
  const data = await file.arrayBuffer();
  signal.throwIfAborted();
  const port = new Worker(new URL("pdfjs-dist/legacy/build/pdf.worker.min.mjs", import.meta.url), { type: "module" });
  const stop = () => port.terminate();
  signal.addEventListener("abort", stop);
  try {
    const { promise } = getDocument({
      data,
      worker: PDFWorker.create({ port }),
      // Better the icon than half a page.
      stopAtErrors: true,
      maxImageSize: 60_000_000,
      useWasm: false,
      verbosity: 0,
    });
    const page = await (await promise).getPage(1);
    const { width, height } = page.getViewport({ scale: 1 });
    const viewport = page.getViewport({ scale: fitted(width, height) });
    canvas.width = Math.ceil(viewport.width);
    canvas.height = Math.ceil(viewport.height);
    await page.render({ canvas, viewport }).promise;
  } finally {
    signal.removeEventListener("abort", stop);
    stop();
  }
}
