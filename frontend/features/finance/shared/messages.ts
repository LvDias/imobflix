import { changeNotSaved } from "@/components/shared/messages";

export { recordGone } from "@/components/shared/messages";
const listIsCurrent = "A lista já mostra a versão atual.";
export const changeNotRemoved = "Nada foi excluído, porque estes dados mudaram em outro lugar.";
export const nothingSaved = `${changeNotSaved} ${listIsCurrent}`;
export const nothingRemoved = `${changeNotRemoved} ${listIsCurrent}`;
export const saveUnconfirmed = "Não deu para confirmar se foi salvo. Confira antes de repetir.";
export const saveUnanswered = "Não deu para confirmar se foi salvo. Verifique sua conexão e confira antes de repetir.";
export const totalsHelp =
  "O total soma o que já foi efetivado e o que está aguardando. Cancelados ficam de fora.";
