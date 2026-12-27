import type { SiteLinks } from "../links";
import { whatsappLink } from "../links";
import { nameOf } from "../text";
import type { Site } from "../types";
import { ContactForm } from "./contact-form";
import { Creci } from "./identity";
import { LookPicture } from "./look-picture";
import type { SendTo } from "./property-page";
import { wrap } from "./site-frame";

export function ContactPage({ site, links, sendTo }: { site: Site; links: SiteLinks; sendTo: SendTo }) {
  const name = nameOf(site);
  const { picture } = site.look.contact_page;
  return (
    <div className={`${wrap} grid gap-8 pt-7 pb-16 lg:grid-cols-2 lg:gap-12`}>
      <div className="grid min-w-0 content-start gap-3">
        <h1>Fale com {name}</h1>
        <Creci site={site} className="text-[1.0625rem]" />
        <p className="text-[clamp(1.125rem,1rem+0.6vw,1.375rem)]">
          {!site.form
            ? "Conte o que você procura."
            : site.whatsapp
              ? "Preencha o formulário ou chame no WhatsApp."
              : "Preencha o formulário."}
        </p>
        {/* On a phone it would only push the form away. */}
        {picture && (
          <LookPicture
            {...{ picture, name, links }}
            sizes="(min-width: 1024px) 50vw, 1px"
            className="mt-5 hidden lg:block"
            photoClassName="aspect-4/3"
          />
        )}
      </div>
      <section aria-label="Pedido de contato" className="grid w-full max-w-lg min-w-0 gap-5 bg-muted p-5">
        <ContactForm
          name={name}
          form={site.form ?? undefined}
          whatsapp={site.whatsapp ? whatsappLink(site.whatsapp) : undefined}
          list={links.list()}
          sendTo={sendTo}
        />
      </section>
    </div>
  );
}
