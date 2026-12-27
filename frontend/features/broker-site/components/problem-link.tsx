"use client";

import { usePathname } from "next/navigation";

const email = process.env.NEXT_PUBLIC_SUPPORT_EMAIL;

export function ProblemLink({ className }: { className?: string }) {
  const path = usePathname();
  if (!email) return null;
  const query = `subject=${encodeURIComponent("Problema em um site")}&body=${encodeURIComponent(`Página: ${path}\n\n`)}`;
  return (
    <li>
      {/* "_top": in the preview on a phone the page has a frame, where the browser may refuse to open an e-mail. */}
      <a href={`mailto:${email}?${query}`} target="_top" className={className}>
        Avisar sobre um problema
      </a>
    </li>
  );
}
