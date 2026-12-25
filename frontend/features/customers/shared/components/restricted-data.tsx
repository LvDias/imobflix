type Field = "document" | "rg" | "address" | "restricted";

// Who came in only through the deal learns that something is missing, never what.
export const isRestricted = (fields: Field[]) => fields.includes("restricted");

export function RestrictedData({ hasLeft }: { hasLeft: boolean }) {
  return (
    <p className="text-sm">
      {hasLeft
        ? "Este cliente saiu da imobiliária. Para fechar, tire ou troque o participante."
        : "Falta dado do cliente. Fale com quem o atende."}
    </p>
  );
}
