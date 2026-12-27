"use client";

import { cn } from "cn";
import { FileText } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { fitted, maxPoints } from "./fitted";

const maxWait = 10_000;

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

// Drawn in the device, from the file just chosen: nothing is read from the server.
// The library of PDF is heavy: only who chooses one downloads it.
async function draw(file: File, canvas: HTMLCanvasElement, signal: AbortSignal) {
  if (file.type.startsWith("image/")) return drawImage(file, canvas);
  const { drawPdf } = await import("./pdf-page");
  return drawPdf(file, canvas, signal);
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
    const timer = setTimeout(() => stopping.abort(), maxWait);
    draw(file, canvas, signal)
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
  return (
    <div aria-hidden className="flex h-32 w-24 shrink-0 items-center justify-center overflow-hidden rounded-md border bg-background">
      {!isDrawn && <FileText className="size-8 text-muted-foreground" />}
      {file && <canvas ref={canvasRef} className={cn("max-h-full max-w-full bg-white", !isDrawn && "hidden")} />}
    </div>
  );
}
