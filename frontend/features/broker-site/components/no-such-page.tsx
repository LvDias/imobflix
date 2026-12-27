"use client";

import { buttonClass } from "./site-button";
import { wrap } from "./site-frame";
import { useSitePathname, useSiteSearch } from "./site-place";

export function NoSuchPage() {
  const query = useSiteSearch();
  query.delete("pagina");
  return (
    <div className={`${wrap} grid justify-items-start gap-4 py-16`}>
      <h1>Esta página da lista não existe mais.</h1>
      <a href={`${useSitePathname()}${query.size ? `?${query}` : ""}`} className={buttonClass("solid")}>
        Ver a primeira página
      </a>
    </div>
  );
}
