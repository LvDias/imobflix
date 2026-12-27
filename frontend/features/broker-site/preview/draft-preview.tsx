"use client";

import { useState } from "react";
import { SitePlace } from "../components/site-place";
import type { Draft } from "../templates/api";
import { previewBase } from "../templates/words";
import { DraftPages } from "./preview-page";
import { PreviewShell } from "./preview-shell";

const base = `${previewBase}/rascunho`;

// The site in an arrangement that is not saved. It has no address, so what was chosen stays behind it.
export function DraftPreview({ draft, className, onClose }: { draft: Draft; className: string; onClose: () => void }) {
  const [href, go] = useState(base);
  const { pathname, search } = new URL(href, window.location.origin);
  return (
    <SitePlace value={{ pathname, search, go }}>
      <PreviewShell onClose={onClose}>
        <div className={`site ${className}`}>
          <DraftPages draft={draft} base={base} />
        </div>
      </PreviewShell>
    </SitePlace>
  );
}
