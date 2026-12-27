import type { SiteLinks } from "../links";
import { whatsappLink } from "../links";
import { nameOf } from "../text";
import type { Site } from "../types";
import { SiteButtonLink, WhatsappButton, type Look } from "./site-button";

export function AskForContact({ site, links, look = "solid" }: { site: Site; links: SiteLinks; look?: Look }) {
  if (!site.form && site.whatsapp) return <WhatsappButton href={whatsappLink(site.whatsapp)} look={look} />;
  return (
    <SiteButtonLink href={links.contact} look={look}>
      Pedir contato
    </SiteButtonLink>
  );
}

export function TellWhatYouWant({ site }: { site: Site }) {
  return <p>Diga o que você procura e {nameOf(site)} fala com você.</p>;
}

export function NoPropertyYet({ site, links }: { site: Site; links: SiteLinks }) {
  return (
    <div className="grid justify-items-start gap-4">
      <h2>Novos imóveis em breve.</h2>
      <TellWhatYouWant site={site} />
      <AskForContact site={site} links={links} />
    </div>
  );
}
