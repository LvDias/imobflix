"use client";

import { cn } from "cn";
import { FileText } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { fitted, maxPoints } from "./fitted";
import { turns } from "./turns";

const maxWait = 10_000;
// One at a time in the whole page: the file just chosen and the ones already saved.
export const drawings = turns(1);

// Read from the start of the file, before the whole photo is opened.
async function pointsOf(file: File) {
  const address = URL.createObjectURL(file);
  try {
    return await new Promise<number>((resolve, reject) => {
      const image = new Image();
      image.onload = () => resolve(image.naturalWidth * image.naturalHeight);
      image.onerror = () => reject(new Error("Not a photo"));
      image.src = address;
    });
  } finally {
    URL.revokeObjectURL(address);
  }
}

async function drawImage(file: File, canvas: HTMLCanvasElement) {
  if ((await pointsOf(file)) > maxPoints) throw new Error("Too large to draw");
  const image = await createImageBitmap(file);
  const scale = fitted(image.width, image.height);
  canvas.width = Math.ceil(image.width * scale);
  canvas.height = Math.ceil(image.height * scale);
  canvas.getContext("2d")?.drawImage(image, 0, 0, canvas.width, canvas.height);
  image.close();
}

// Drawn in the device.
// The library of PDF is heavy: only who chooses one downloads it.
async function draw(file: File, canvas: HTMLCanvasElement, signal: AbortSignal) {
  if (file.type.startsWith("image/")) return drawImage(file, canvas);
  const { drawPdf } = await import("./pdf-page");
  return drawPdf(file, canvas, signal);
}

/** Ends with the signal, whatever it waits for, so that the next one in the line can start. */
export function drawFile(file: File, canvas: HTMLCanvasElement, signal: AbortSignal) {
  const stopped = new Promise<never>((_resolve, reject) => {
    signal.addEventListener("abort", () => reject(signal.reason), { once: true });
  });
  return Promise.race([draw(file, canvas, signal), stopped]);
}

/** The first page or the photo, small. Without a file, or with one that cannot be drawn, an icon. */
export function FilePreview({ file }: { file?: File }) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [drawn, setDrawn] = useState<File>();
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!file || !canvas) return;
    const stopping = new AbortController();
    const { signal } = stopping;
    let timer: ReturnType<typeof setTimeout> | undefined;
    drawings(signal, () => {
      timer = setTimeout(() => stopping.abort(), maxWait);
      return drawFile(file, canvas, signal);
    })
      .then(
        () => signal.aborted || setDrawn(file),
        () => {},
      )
      .finally(() => clearTimeout(timer));
    return () => {
      clearTimeout(timer);
      stopping.abort();
    };
  }, [file]);
  const isDrawn = file !== undefined && drawn === file;
  return <PreviewBox canvasRef={file && canvasRef} isDrawn={isDrawn} />;
}

export function PreviewBox({
  ref,
  canvasRef,
  isDrawn,
}: {
  ref?: React.Ref<HTMLDivElement>;
  canvasRef?: React.Ref<HTMLCanvasElement>;
  isDrawn: boolean;
}) {
  return (
    <div
      ref={ref}
      aria-hidden
      className="flex h-32 w-24 shrink-0 items-center justify-center overflow-hidden rounded-md border bg-background"
    >
      {!isDrawn && <FileText className="size-8 text-muted-foreground" />}
      {canvasRef && <canvas ref={canvasRef} className={cn("max-h-full max-w-full bg-white", !isDrawn && "hidden")} />}
    </div>
  );
}
