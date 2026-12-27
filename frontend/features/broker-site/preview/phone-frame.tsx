"use client";

import { useRef, useState } from "react";
import { createPortal } from "react-dom";
import { FrameContext } from "./frame-context";

const isLoaded = (sheet: HTMLLinkElement) =>
  new Promise<void>((done) => {
    sheet.addEventListener("load", () => done(), { once: true });
    sheet.addEventListener("error", () => done(), { once: true });
  });

// The width of a phone needs a document of its own, because the pages follow the width of the window. The document is empty,
// and this page draws in it: no address of the app is ever opened inside a frame.
export function PhoneFrame({ children }: { children: React.ReactNode }) {
  const [body, setBody] = useState<HTMLElement | null>(null);
  const loading = useRef<Document>(undefined);

  const prepare = async (frame: Document | null) => {
    if (!frame || loading.current === frame) return;
    loading.current = frame;
    setBody(null);
    frame.documentElement.lang = document.documentElement.lang;
    frame.documentElement.className = document.documentElement.className;
    const styles = [...document.querySelectorAll('link[rel="stylesheet"], style')].map((style) => frame.importNode(style, true));
    const sheets = styles.filter((style) => style.localName === "link") as HTMLLinkElement[];
    const allLoaded = Promise.all(sheets.map(isLoaded));
    frame.head.append(...styles);
    await allLoaded;
    if (loading.current === frame) setBody(frame.body);
  };

  return (
    <iframe
      title="Prévia no celular"
      srcDoc="<!doctype html><html><head></head><body></body></html>"
      onLoad={(event) => void prepare(event.currentTarget.contentDocument)}
      className="mx-auto h-full max-h-211 w-97.5 shrink-0 rounded-lg border bg-white shadow-sm"
    >
      {body && createPortal(<FrameContext value={body}>{children}</FrameContext>, body)}
    </iframe>
  );
}
