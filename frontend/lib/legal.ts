import { brandName } from "./brand";

export type LegalVersion = { number: string; effectiveOn: string; changes: string[] };
// Newest first, with what changed in each one after the first. A version that is not in force yet may be here already: the
// API says which one is. Publish it here, with its text in legal-texts.ts, before turning it on in TERMS_VERSIONS.
export const legalVersions: LegalVersion[] = [{ number: "0.1", effectiveOn: "2026-12-21", changes: [] }];
export const versionText = ({ number, effectiveOn }: LegalVersion) =>
  `Versão ${number}, de ${new Date(effectiveOn).toLocaleDateString("pt-BR", { dateStyle: "long", timeZone: "UTC" })}.`;
// The number of the text below, not of the terms: it changes only when this text does.
export const marketingConsentVersion = "0.1";
export const marketingConsentText = `Quero receber novidades e ofertas do ${brandName}`;
