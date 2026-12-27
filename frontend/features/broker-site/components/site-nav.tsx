"use client";

import Link from "next/link";
import type { SiteLinks } from "../links";
import { useSitePathname } from "./site-place";

export function SiteNav({ links }: { links: Pick<SiteLinks, "about" | "contact"> & { list: string } }) {
  const path = useSitePathname();
  const pages = [
    { href: links.list, label: "Imóveis" },
    { href: links.about, label: "Sobre" },
    { href: links.contact, label: "Contato" },
  ];
  return (
    <nav aria-label="Páginas do site">
      <ul className="flex flex-wrap gap-x-6">
        {pages.map(({ href, label }) => (
          <li key={href}>
            <Link
              href={href}
              prefetch={false}
              aria-current={path === href ? "page" : path.startsWith(`${href}/`) ? "true" : undefined}
              className="flex min-h-12 items-center border-b-[3px] border-transparent hover:border-(--site-accent) aria-[current]:border-(--site-accent)"
            >
              {label}
            </Link>
          </li>
        ))}
      </ul>
    </nav>
  );
}
