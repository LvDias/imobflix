"use client";

import { usePathname, useSearchParams } from "next/navigation";
import { buttonClass } from "./site-button";
import { wrap } from "./site-frame";

export function NoSuchPage() {
  const query = new URLSearchParams(useSearchParams());
  query.delete("pagina");
  return (
    <div className={`${wrap} grid justify-items-start gap-4 py-16`}>
      <h1>Esta página da lista não existe mais.</h1>
      <a href={`${usePathname()}${query.size ? `?${query}` : ""}`} className={buttonClass("solid")}>
        Ver a primeira página
      </a>
    </div>
  );
}
