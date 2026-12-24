import { brandName } from "./brand";

export const legalVersion = { number: "0.1", date: "21 de dezembro de 2026" };
// What changed in each version after the first, newest first. The page of the acceptance shows only what is here:
// publish the texts and the lines before turning a version on in TERMS_VERSIONS.
export const newTermsVersions: { number: string; effectiveOn: string; changes: string[] }[] = [];
// The number of the text below, not of the terms: it changes only when this text does.
export const marketingConsentVersion = "0.1";
export const marketingConsentText = `Quero receber novidades e ofertas do ${brandName}`;
