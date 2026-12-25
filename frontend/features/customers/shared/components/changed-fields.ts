const fieldNames: Record<string, string> = {
  contact_type: "tipo",
  name: "nome",
  whatsapp: "WhatsApp",
  email: "e-mail",
  document: "CPF ou CNPJ",
  rg: "RG",
  rg_issuer: "órgão emissor",
  birth_date: "nascimento",
  marital_status: "estado civil",
  profession: "profissão",
  address: "endereço",
  profiles: "perfis",
  notes: "anotações",
  source: "origem",
  legal_basis: "base legal",
  first_contact_on: "primeiro contato",
  external_reference: "referência importada",
  value_cents: "valor",
  due_on: "prazo",
  property_title: "título do imóvel",
  development: "empreendimento",
  floor_plan: "planta",
  property_use: "uso do imóvel",
  property_type: "tipo do imóvel",
  description: "descrição",
  contract_url: "link do contrato",
  fee: "honorários",
  assignees: "responsáveis",
  parties: "participantes",
};

// A page older than the server may not know a name: it is left out.
export const withNames = (sentence: string, changed: string[], names: Record<string, string>) => {
  const known = changed.flatMap((one) => names[one] ?? []);
  return known.length > 0 ? `${sentence}: ${known.join(", ")}` : sentence;
};

export const contactEdited = (fields: string[]) => withNames("Cadastro alterado", fields, fieldNames);
export const dealEdited = (fields: string[]) => withNames("Negócio alterado", fields, fieldNames);
export const contactMerged = "Outro cadastro unido a este";
export const contactAssigned = "Responsável pelo cliente alterado";
