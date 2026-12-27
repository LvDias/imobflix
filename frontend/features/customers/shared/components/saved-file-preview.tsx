"use client";

import { useEffect, useEffectEvent, useRef, useState } from "react";
import { drawFile, drawings, PreviewBox } from "./file-preview";
import { turns } from "./turns";

export type LoadPreview = (signal: AbortSignal) => Promise<File>;

const maxDownload = 60_000;
// Less than for a file just chosen: this one opens by itself.
const maxDrawing = 3_000;
const downloads = turns(2);

/**
 * The same for a file that is already saved. Each one that arrives is in the audit, so it is asked for only when it is
 * seen, which a closed row is not, and only once: neither a refusal nor closing and opening the row asks again.
 */
export function SavedFilePreview({ load }: { load: LoadPreview }) {
  const boxRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const isOver = useRef(false);
  const [isDrawn, setDrawn] = useState(false);
  const read = useEffectEvent(load);

  useEffect(() => {
    const [box, canvas] = [boxRef.current, canvasRef.current];
    if (!box || !canvas || isOver.current) return;
    const leaving = new AbortController();
    let unseen: AbortController | undefined;

    async function show(waiting: AbortSignal, target: HTMLCanvasElement) {
      let isAsked = false;
      try {
        const file = await downloads(waiting, () => {
          isAsked = true;
          observer.disconnect();
          return read(AbortSignal.any([leaving.signal, AbortSignal.timeout(maxDownload)]));
        });
        await drawings(leaving.signal, () => {
          const signal = AbortSignal.any([leaving.signal, AbortSignal.timeout(maxDrawing)]);
          return drawFile(file, target, signal).then(() => signal.throwIfAborted());
        });
        setDrawn(true);
      } catch {
        // The icon stays.
      }
      if (isAsked && !leaving.signal.aborted) isOver.current = true;
    }

    const observer = new IntersectionObserver((entries) => {
      const isSeen = entries.at(-1)?.isIntersecting;
      if (!isSeen) {
        unseen?.abort();
        unseen = undefined;
      } else if (!unseen) {
        unseen = new AbortController();
        void show(AbortSignal.any([unseen.signal, leaving.signal]), canvas);
      }
    });
    observer.observe(box);
    return () => {
      observer.disconnect();
      leaving.abort();
    };
  }, []);

  return <PreviewBox ref={boxRef} canvasRef={canvasRef} isDrawn={isDrawn} />;
}
