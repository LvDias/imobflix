type Field = "document" | "rg" | "address" | "restricted";

// Who came in only through the deal learns that something is missing, never what.
export const isRestricted = (fields: Field[]) => fields.includes("restricted");

type Party = { is_main: boolean; left_on?: string | null };

export const hasMainLeft = (parties: Party[]) => parties.some(({ is_main, left_on }) => is_main && left_on);

// `onShowParties` is for outside the participants, where who left is removed.
export function RestrictedData({ party, onShowParties }: { party: Party | undefined; onShowParties?: () => void }) {
  if (!party?.left_on) return <p className="text-sm">Falta dado do cliente. Fale com quem o atende.</p>;
  // The API refuses another main customer in the place of who came with somebody else.
  if (party.is_main) {
    return (
      <p className="text-sm">
        O cliente principal saiu da imobiliária, e não dá para colocar outro no lugar dele. Para vender a outra pessoa, crie um
        negócio novo.
      </p>
    );
  }
  return (
    <div className="text-sm">
      <p>Este cliente saiu da imobiliária. Para fechar, remova-o do negócio{onShowParties && " em Participantes"}.</p>
      {onShowParties && (
        <button
          type="button"
          className="inline-flex min-h-11 items-center text-left text-primary underline md:min-h-6"
          onClick={onShowParties}
        >
          Ver participantes
        </button>
      )}
    </div>
  );
}
