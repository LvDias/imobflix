"use client";

import { usePathname } from "next/navigation";

const email = process.env.NEXT_PUBLIC_SUPPORT_EMAIL;

export function ProblemLink({ className }: { className?: string }) {
  const path = usePathname();
  if (!email) return null;
  const query = `subject=${encodeURIComponent("Problema em um site")}&body=${encodeURIComponent(`Página: ${path}\n\n`)}`;
  return (
    <li>
      <a href={`mailto:${email}?${query}`} className={className}>
        Avisar sobre um problema
      </a>
    </li>
  );
}
