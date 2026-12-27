import type { Purpose } from "./types";

export const purposeWords: Record<Purpose, string> = { sale: "comprar", rent: "alugar" };

// Every link of a site is written here, from a base: "/corretor/ana-exemplo" today, nothing in a domain of their own.
export function siteLinks(base: string) {
  return {
    home: base || "/",
    list: (purpose?: Purpose) => `${base}/imoveis${purpose ? `?finalidade=${purposeWords[purpose]}` : ""}`,
    listing: (slug: string) => `${base}/imoveis/${slug}`,
    about: `${base}/sobre`,
    contact: `${base}/contato`,
  };
}

export type SiteLinks = ReturnType<typeof siteLinks>;

export function whatsappLink(number: string, listing?: { code: string; isOnlyToRent: boolean }) {
  const text = listing
    ? `Olá! Vi o imóvel ${listing.code} ${listing.isOnlyToRent ? "para alugar " : ""}no seu site.`
    : "Olá! Vi o seu site e quero falar sobre um imóvel.";
  return `https://wa.me/${number.replace(/\D/g, "")}?text=${encodeURIComponent(text)}`;
}
