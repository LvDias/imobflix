import { z } from "zod";
import { creciNumber, type Broker } from "./broker-text";
import { copySchema } from "./copy-schema";

export const maxReaders = 30;
export const noReader = "Adicione pelo menos um corretor.";
export const notAdded = "Toque em Adicionar para pôr este CRECI na lista, ou apague o número.";

export const offerSchema = (asksPartners: boolean) =>
  copySchema
    .extend({
      is_on_site: z.boolean(),
      is_in_catalogue: z.boolean(),
      audience: z.enum(["everyone", "chosen"]),
      readers: z.array(z.custom<Broker>()),
      // What is typed to look for one of them. It is never sent with the others.
      creci: z.string(),
      confirms_partners: z.boolean(),
    })
    .superRefine(({ audience, confirms_partners, creci, is_in_catalogue, is_on_site, readers }, context) => {
      const refuse = (path: string, message: string) => context.addIssue({ code: "custom", path: [path], message });
      if (!is_on_site && !is_in_catalogue) refuse("is_in_catalogue", "Escolha pelo menos um lugar.");
      if (!is_in_catalogue) return;
      if (audience === "chosen" && creci.trim()) refuse("creci", notAdded);
      else if (audience === "chosen" && readers.length === 0) refuse("readers", noReader);
      if (asksPartners && !confirms_partners) {
        refuse("confirms_partners", "Confirme na autorização assinada antes de pôr no catálogo.");
      }
    });

export type OfferValues = z.input<ReturnType<typeof offerSchema>>;
export type CheckedOffer = z.output<ReturnType<typeof offerSchema>>;

export const crecisOf = (readers: Broker[]) => readers.map(({ creci }) => ({ number: creciNumber(creci), state: creci.state }));
