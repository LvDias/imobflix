import { seesEverything, type Member, type Origin } from "@/features/customers/shared/api/use-ownership";

// Whoever brought the customer stops seeing it on giving it to the agency, unless in charge of it.
export const losesOnGiving = (origin: Origin, broker: Member) =>
  origin.ownership === "broker" && broker.id !== origin.assignee_id && !seesEverything(broker);

export function RequestConsequences({ origin, broker }: { origin: Origin; broker: Member }) {
  const { name, is_current_user: isReader } = broker;
  const items: React.ReactNode[] = [];
  if (origin.ownership === "agency") {
    if (isReader) {
      items.push(
        "Você passa a ser quem trouxe este cliente. Se sair da imobiliária, ele vai com você, pela regra que você aceitou.",
      );
    } else {
      items.push(
        `${name} passa a ser quem trouxe este cliente. Se sair da imobiliária, o cliente vai junto, pela regra da imobiliária.`,
        `Só ${name} vai poder remover o cliente e os negócios dele.`,
      );
    }
  } else {
    if (losesOnGiving(origin, broker)) {
      const inCharge = origin.assignee_id ? "Outra pessoa é a responsável por ele." : "Ninguém é responsável por ele.";
      items.push(
        isReader ? (
          <>
            <strong className="font-semibold">Você deixa de ver este cliente na hora.</strong> {inCharge} Você continua
            vendo os negócios de que cuida, mas perde os follow-ups sem negócio.
          </>
        ) : (
          <>
            <strong className="font-semibold">{name} deixa de ver este cliente na hora,</strong> porque não é responsável
            por ele. Continua vendo os negócios de que cuida, mas perde os follow-ups sem negócio.
          </>
        ),
      );
    } else if (broker.id === origin.assignee_id) {
      items.push(
        isReader
          ? "Você continua como responsável e continua vendo o cadastro."
          : `${name} continua como responsável.`,
      );
    }
    items.push(
      isReader
        ? "Os valores que você podia recuperar com “Voltar ao meu valor” são apagados."
        : `${name} não pode mais voltar aos valores que tinha preenchido.`,
      isReader
        ? "Se você sair da imobiliária, o cliente fica nela."
        : `Se ${name} sair da imobiliária, o cliente fica nela.`,
    );
  }
  return (
    <ul className="list-disc space-y-2 pl-5 text-sm wrap-anywhere">
      {items.map((item, index) => (
        <li key={index}>{item}</li>
      ))}
    </ul>
  );
}
