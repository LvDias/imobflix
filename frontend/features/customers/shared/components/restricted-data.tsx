type Field = "document" | "rg" | "address" | "restricted";

// Who came in only through the deal learns that something is missing, never what.
export const isRestricted = (fields: Field[]) => fields.includes("restricted");

export function RestrictedData() {
  return <p className="text-sm">Falta dado do cliente. Fale com quem o atende.</p>;
}
