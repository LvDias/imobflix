import Link from "next/link";
import { brandName } from "@/lib/brand";
import type { SiteLinks } from "../links";
import { nameOf } from "../text";
import type { Site } from "../types";
import { Face, Identity } from "./identity";
import { OutsideLink, linkClass } from "./site-button";
import { ProblemLink } from "./problem-link";
import { SiteNav } from "./site-nav";

export const accents: Record<Site["accent"], string> = {
  black: "var(--primary)",
  gray: "var(--label-gray)",
  red: "var(--label-red)",
  orange: "var(--label-orange)",
  mustard: "var(--label-mustard)",
  green: "var(--label-green)",
  blue: "var(--label-blue)",
  purple: "var(--label-purple)",
  pink: "var(--label-pink)",
};

export const wrap = "mx-auto w-full max-w-[75rem] px-4 md:px-6";

type SiteFrameProps = { site: Site; links: SiteLinks; notice?: React.ReactNode; children: React.ReactNode };

// `notice` is the bar of the preview, above everything.
export function SiteFrame({ site, links, notice, children }: SiteFrameProps) {
  const name = nameOf(site);
  const brand = "flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1";
  return (
    <div style={{ "--site-accent": accents[site.accent] } as React.CSSProperties}>
      <a href="#conteudo" className="sr-only bg-background px-4 py-3 focus:not-sr-only focus:absolute focus:z-20">
        Pular para o conteúdo
      </a>
      {notice}
      <header className={`${wrap} flex flex-wrap items-center justify-between gap-x-8 pt-3`}>
        <Link href={links.home} prefetch={false} className={`${brand} flex-[0_1_24rem]`}>
          <Face site={site} />
          <Identity site={site} />
        </Link>
        <SiteNav links={{ list: links.list(), about: links.about, contact: links.contact }} />
      </header>
      <main id="conteudo" tabIndex={-1} className="outline-none">
        {children}
      </main>
      <footer className="border-t text-sm">
        <div className={`${wrap} grid gap-6 pt-8 pb-10 lg:grid-cols-[18rem_1fr]`}>
          <div className={brand}>
            <Face site={site} />
            <Identity site={site} />
          </div>
          <div className="min-w-0">
            <p>As informações podem mudar sem aviso. Confirme preço e disponibilidade com {name}.</p>
            <ul className="flex flex-wrap gap-x-6 *:flex *:min-h-11 *:items-center">
              <li>
                <OutsideLink href="/privacidade" className={linkClass}>
                  Como o {brandName} trata os dados
                </OutsideLink>
              </li>
              {site.form?.policy_url && (
                <li>
                  <OutsideLink href={site.form.policy_url} className={linkClass}>
                    Política de privacidade de {site.form.policy_name ?? name}
                  </OutsideLink>
                </li>
              )}
              <ProblemLink className={linkClass} />
            </ul>
            <p>Site feito com {brandName}</p>
          </div>
        </div>
      </footer>
    </div>
  );
}
