import { formatDay } from "@/components/shared/business-date";
import { documentLabels, formatDocument } from "@/components/shared/document-number";
import { formatInternationalPhone } from "@/components/shared/international-phone";
import { formatMoney } from "@/components/shared/money";
import { formatZipCode } from "@/components/shared/zip-code";
import { isAnonymized } from "@/features/customers/shared/api/use-lost-participants";
import { maritalStatusLabels } from "@/features/customers/shared/components/personal-labels";
import { holderOf, readTemplate, type DealField, type PersonField } from "@/features/customers/shared/schemas/template-fields";
import type { components } from "@/lib/api/schema";
import type { PropertyAddress } from "../api/use-property-address";
import { amountInWords } from "./amount-in-words";

type Schemas = components["schemas"];
type Deal = Pick<Schemas["DealDto"], "property_title" | "value_cents" | "fee" | "parties" | "linked_property">;
type Party = Schemas["DealPartyDto"];
export type Contact = Schemas["ContactDto"];
type Numbered = "cpf" | "rg";

export type FilledPiece = { text: string; is?: "blank" | "revealed" };
export type Filling = {
  deal: Deal;
  // Null when the API refuses the customer to this person.
  contacts: ReadonlyMap<string, Contact | null>;
  // Null when the deal has no property, or the API refuses it to this person.
  propertyAddress: PropertyAddress | null;
  hasExtraFields: boolean;
  revealed: Readonly<Record<string, string | undefined>>;
  canSeeDocuments: boolean;
  today: string;
};

const blank = (why: "falta" | "não mostrado" | "sem acesso", what: string): FilledPiece => ({
  text: `________ [${why}: ${what}]`,
  is: "blank",
});

const ofHolder = (field: PersonField) => blank("falta", `${field.label} do ${holderOf(field)}`);

const isThere = (party: Party) => !isAnonymized(party) && !party.left_on;
// With the version: a number corrected meanwhile is another one, and nobody asked to see it.
export const revealKey = ({ id, version }: Pick<Contact, "id" | "version">, key: Numbered) => `${id} ${version} ${key}`;
const isNumber = (key: PersonField["key"]): key is Numbered => key === "cpf" || key === "rg";

function dealValue({ key }: DealField, { deal, propertyAddress, today }: Filling) {
  const money = (cents: number | null | undefined) => (cents == null ? undefined : `R$ ${formatMoney(cents)}`);
  if (key === "imovel") return deal.property_title;
  if (key === "valor") return money(deal.value_cents);
  if (key === "comissao") return money(deal.fee?.amount_cents);
  if (key === "valor_extenso") return amountInWords(deal.value_cents);
  if (key === "comissao_extenso") return amountInWords(deal.fee?.amount_cents);
  if (key === "endereco_imovel") return propertyAddress && addressOf(propertyAddress);
  return formatDay(today);
}

const named = (name: string, value: string | null | undefined) =>
  value && (value.toLowerCase().startsWith(name.toLowerCase()) ? value : `${name} ${value}`);

// The same six that the closing asks for: half an address in a contract looks whole.
function addressOf({ zip_code, street, number, complement, block, unit, district, city, state }: Partial<PropertyAddress>) {
  if (!zip_code || !street || !number || !district || !city || !state) return;
  const inside = [complement, named("Bloco", block), named("Unidade", unit)];
  return [street, number, ...inside, district, `${city}/${state}`, `CEP ${formatZipCode(zip_code)}`].filter(Boolean).join(", ");
}

function contactValue(key: Exclude<PersonField["key"], "name" | "whatsapp" | Numbered>, contact: Contact) {
  if (key === "estado_civil") return contact.marital_status && maritalStatusLabels[contact.marital_status];
  if (key === "profissao") return contact.profession;
  if (key === "endereco") return addressOf(contact);
  return contact.email;
}

const labelOfNumber = (key: Numbered, contact: Contact) =>
  key === "cpf" ? documentLabels[contact.document?.type ?? "cpf"] : "RG";

function personPiece(field: PersonField, party: Party, filling: Filling): FilledPiece {
  const { key, label } = field;
  if (!isThere(party)) return ofHolder(field);
  if (key === "name") return { text: party.name };
  const what = `${label} de ${party.name}`;
  if (key === "whatsapp") return party.whatsapp ? { text: formatInternationalPhone(party.whatsapp) } : blank("falta", what);
  const contact = party.access === "deal" ? null : filling.contacts.get(party.contact_id);
  if (!contact) return blank("sem acesso", what);
  if (contact.anonymized_on) return ofHolder(field);
  if (!isNumber(key)) {
    const text = contactValue(key, contact);
    return text ? { text } : blank("falta", what);
  }
  if (!filling.canSeeDocuments) return blank("sem acesso", what);
  const number = `${labelOfNumber(key, contact)} de ${party.name}`;
  const saved = key === "cpf" ? contact.document : contact.rg;
  if (!saved) return blank("falta", number);
  const value = filling.revealed[revealKey(contact, key)];
  if (!value) return blank("não mostrado", number);
  return { text: key === "cpf" && contact.document ? formatDocument(contact.document.type, value) : value, is: "revealed" };
}

const partiesOf = ({ role }: PersonField, { parties }: Deal) => parties.filter((party) => party.role === role);

export function fillTemplate(text: string, filling: Filling): FilledPiece[] {
  return readTemplate(text, filling.hasExtraFields).flatMap(({ text: written, field }): FilledPiece[] => {
    if (!field) return [{ text: written }];
    if (field.of === "deal") {
      const value = dealValue(field, filling);
      return [value ? { text: value } : blank("falta", field.label)];
    }
    const people = partiesOf(field, filling.deal);
    if (people.length === 0) return [ofHolder(field)];
    return people.flatMap((party, index) => {
      const piece = personPiece(field, party, filling);
      return index === 0 ? [piece] : [{ text: index === people.length - 1 ? " e " : ", " }, piece];
    });
  });
}

const personFieldsOf = (text: string) =>
  readTemplate(text).flatMap(({ field }) => (field?.of === "person" && field.key !== "name" && field.key !== "whatsapp" ? [field] : []));

// Only who the template needs, and only who this person may see in full.
export const contactsToRead = (text: string, deal: Deal) => [
  ...new Set(
    personFieldsOf(text)
      .flatMap((field) => partiesOf(field, deal))
      .filter((party) => isThere(party) && party.access !== "deal")
      .map(({ contact_id }) => contact_id),
  ),
];

export const propertyToRead = (text: string, { linked_property: linked }: Deal, hasExtraFields: boolean) =>
  linked && !linked.is_removed && readTemplate(text, hasExtraFields).some(({ field }) => field?.key === "endereco_imovel")
    ? linked.id
    : undefined;

export type ProtectedNumber = { id: string; contactId: string; key: Numbered; label: string };

export function numbersToReveal(text: string, { deal, contacts, canSeeDocuments }: Filling): ProtectedNumber[] {
  if (!canSeeDocuments) return [];
  const asked = personFieldsOf(text).flatMap((field) => {
    const { key } = field;
    if (!isNumber(key)) return [];
    return partiesOf(field, deal).flatMap((party) => {
      const contact = isThere(party) && party.access !== "deal" ? contacts.get(party.contact_id) : null;
      if (!contact || contact.anonymized_on || !(key === "cpf" ? contact.document : contact.rg)) return [];
      return [{ id: revealKey(contact, key), contactId: contact.id, key, label: `${labelOfNumber(key, contact)} de ${party.name}` }];
    });
  });
  return [...new Map(asked.map((number) => [number.id, number])).values()];
}
