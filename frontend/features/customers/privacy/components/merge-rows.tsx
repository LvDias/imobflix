import { documentLabels } from "@/components/shared/document-number";
import { formatInternationalPhone } from "@/components/shared/international-phone";
import { MaskedValue } from "@/components/shared/sensitive-field";
import { formatZipCode } from "@/components/shared/zip-code";
import { profileLabels } from "@/features/customers/shared/components/contact-profiles";
import { formatDay } from "@/features/customers/shared/components/dates";
import { sourceLabels } from "@/features/customers/shared/components/lead-sources";
import { legalBasisLabels, maritalStatusLabels } from "@/features/customers/shared/components/personal-labels";
import type { Contact, DifferentField } from "../api/use-privacy";

type Lines = (string | null | undefined)[];
type Field = {
  label: string;
  id?: DifferentField;
  lines: (contact: Contact) => Lines;
  show?: (lines: Lines) => React.ReactNode;
};
export type MergeRow = { label: string; value: React.ReactNode; outcome: React.ReactNode; isLost: boolean };

const typeLabels = { person: "Pessoa física", company: "Pessoa jurídica" };
const joined = (lines: Lines) => lines.filter(Boolean).join(", ");

const taxDocument: Field = {
  label: "CPF ou CNPJ",
  id: "document",
  lines: ({ document }) => [document && `${document.type} ${document.ending ?? ""}`],
  show: ([saved = ""]) => {
    const [type, ending] = (saved ?? "").split(" ");
    return (
      <>
        {type === "cnpj" ? documentLabels.cnpj : documentLabels.cpf} <MaskedValue saved={{ type, ending }} />
      </>
    );
  },
};

const fields: Field[] = [
  { label: "Nome", lines: ({ name }) => [name] },
  {
    label: "WhatsApp",
    lines: ({ whatsapp }) => [formatInternationalPhone(whatsapp)],
    show: ([phone]) => <span className="whitespace-nowrap large-text:whitespace-normal">{phone}</span>,
  },
  { label: "E-mail", lines: ({ email }) => [email] },
  { label: "Tipo", lines: ({ contact_type }) => [typeLabels[contact_type]] },
  taxDocument,
  {
    label: "RG",
    id: "rg",
    lines: ({ rg, rg_issuer }) => [rg && ` ${rg.ending ?? ""}`, rg_issuer],
    show: ([rg, issuer]) => (
      <>
        {rg && <MaskedValue saved={{ ending: rg.trim() }} />}
        {rg && issuer && " · "}
        {issuer}
      </>
    ),
  },
  { label: "Nascimento", lines: ({ birth_date }) => [birth_date && formatDay(birth_date)] },
  { label: "Estado civil", lines: ({ marital_status }) => [marital_status && maritalStatusLabels[marital_status]] },
  { label: "Profissão", lines: ({ profession }) => [profession] },
  {
    label: "Endereço",
    lines: ({ street, number, complement, district, city, state, zip_code }) => [
      street,
      number,
      complement,
      district,
      city,
      state,
      zip_code && formatZipCode(zip_code),
    ],
  },
  { label: "Perfis", lines: ({ profiles }) => [joined(profiles.map((profile) => profileLabels[profile]).toSorted())] },
  { label: "Origem", lines: ({ source }) => [source && sourceLabels[source]] },
  { label: "Primeiro contato em", lines: ({ first_contact_on }) => [formatDay(first_contact_on)] },
  { label: "Base legal", lines: ({ legal_basis }) => [legalBasisLabels[legal_basis]] },
  { label: "Referência importada", lines: ({ external_reference }) => [external_reference] },
  { label: "Anotações", lines: ({ notes }) => [notes] },
];

export function mergeRows(kept: Contact, discarded: Contact, different?: DifferentField[]): MergeRow[] {
  return fields.flatMap((field) => {
    const { label, id, lines, show = joined } = field;
    const own = lines(kept);
    const other = lines(discarded);
    if (!own.some(Boolean) && !other.some(Boolean)) return [];
    // The masked numbers look the same, but the API compared the whole ones.
    if (id && different?.includes(id) && own[0] === other[0]) {
      const [number, issuer] = other;
      const outcome =
        id === "document"
          ? "É diferente no outro cadastro, com o mesmo final. Assim não dá para unir."
          : ["Será descartado: RG diferente", number?.trim() && ", com o mesmo final", issuer && ` · ${issuer}`]
              .filter(Boolean)
              .join("");
      return { label, value: show(own), outcome, isLost: true };
    }
    if (own.some((line, index) => line && other[index] && line !== other[index])) {
      const outcome =
        field === taxDocument ? (
          <>É diferente no outro cadastro: {show(other)}. Assim não dá para unir.</>
        ) : (
          <>Será descartado: {show(other)}</>
        );
      return { label, value: show(own), outcome, isLost: true };
    }
    if (id && !different && own[0] && other[0]) {
      const loss = id === "document" ? "não dá para unir" : "o do outro cadastro será descartado";
      const outcome = `Só comparamos o final. Se os números forem diferentes, ${loss}.`;
      return { label, value: show(own), outcome, isLost: true };
    }
    const value = show(own.map((line, index) => line || other[index]));
    if (!own.some(Boolean)) return { label, value, outcome: "Vem do outro cadastro", isLost: false };
    const completed = own.some((line, index) => !line && other[index]);
    const outcome = completed ? "Completado com o outro cadastro" : "Fica como está";
    return { label, value, outcome, isLost: false };
  });
}
