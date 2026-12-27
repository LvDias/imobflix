import type { SiteLinks } from "../links";
import { inWords, nameOf } from "../text";
import type { Site } from "../types";
import { Creci } from "./identity";
import { SiteButtonLink } from "./site-button";
import { wrap } from "./site-frame";
import { SitePhoto } from "./site-photo";

function Facts({ title, items }: { title: string; items: string[] }) {
  if (!items.length) return null;
  return (
    <section className="min-w-0">
      <h2 className="mb-3 text-2xl!">{title}</h2>
      <ul className="*:py-1">
        {items.map((item) => (
          <li key={item}>{item}</li>
        ))}
      </ul>
    </section>
  );
}

export function AboutPage({ site, links }: { site: Site; links: SiteLinks }) {
  const name = nameOf(site);
  const hasPhoto = site.portrait.length > 0;
  const presentation = site.presentation?.trim() || (site.cities.length ? `${name} atende em ${inWords(site.cities)}.` : "");
  return (
    <div className={`${wrap} grid gap-8 pt-6 pb-16 ${hasPhoto ? "lg:grid-cols-2 lg:gap-x-12" : ""}`}>
      {hasPhoto && (
        <SitePhoto
          images={site.portrait}
          alt={`Foto de ${name}`}
          sizes="(min-width: 1024px) 50vw, 100vw"
          isFirst
          className="site-steps aspect-5/4 w-full"
        />
      )}
      <div className="grid min-w-0 max-w-prose content-center justify-items-start gap-4">
        <h1>Sobre {name}</h1>
        <Creci site={site} className="text-[1.0625rem]" />
        {presentation && <p className="whitespace-pre-line">{presentation}</p>}
        <div className="mt-3 flex flex-wrap gap-3">
          <SiteButtonLink href={links.contact}>Falar com {name}</SiteButtonLink>
          {site.total > 0 && (
            <SiteButtonLink href={links.list()} look="outline">
              Ver imóveis
            </SiteButtonLink>
          )}
        </div>
      </div>
      <div className={`grid gap-8 border-t pt-8 sm:grid-cols-3 ${hasPhoto ? "lg:col-span-2" : ""}`}>
        <Facts title="Onde atende" items={[...site.cities, ...site.neighborhoods]} />
        <Facts title="Especialidades" items={site.specialties} />
        <Facts title="Idiomas" items={site.languages} />
      </div>
    </div>
  );
}
