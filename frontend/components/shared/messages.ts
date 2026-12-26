export const requiredField = "Preencha este campo.";
export const checkConnection = "Verifique sua conexão e tente de novo.";
export const ourFailure = "O problema é nosso, não da sua conexão. Tente de novo em alguns minutos.";
export const submitFailed = `Não foi possível concluir. ${checkConnection}`;
export const serverFailed = `Não foi possível concluir. ${ourFailure}`;
// A 404 never says which one: removed, or out of what this person sees.
export const notFoundText = (what: string) => `Não encontramos ${what}. Ele pode já ter sido removido ou ter saído da sua lista.`;
export const recordGone = "Este registro não existe mais.";
export const accountNotSwitched = "Não foi possível trocar de conta. Tente de novo.";
export const accountNotOpened = "Não foi possível abrir esta conta.";
export const actionForbidden = "Você não tem permissão para fazer isso.";
export const termsChanged = "Nada foi salvo. Os Termos de uso mudaram. Aceite a versão nova e salve de novo.";
export const leftBeforeSaved = "Nada foi salvo: você saiu antes de a página terminar de carregar.";
export const maybeRegistered = "Não deu para confirmar se foi salvo. Confira antes de registrar de novo.";
export const termsWaiting = "Os Termos de uso mudaram. Aceite a versão nova para continuar.";
export const passwordAgain = "Digite a senha de novo.";
export const staleVersion = "Estes dados foram alterados em outro lugar. Recarregue para ver a versão atual.";
export const changeNotSaved = "Sua alteração não foi salva, porque estes dados mudaram em outro lugar.";
export const pageForbidden = {
  title: "Acesso não permitido",
  description: "Você não tem permissão para ver esta página.",
};

export function tooManyAttempts(retryAfterSeconds?: number) {
  if (!retryAfterSeconds) return "Muitas tentativas. Aguarde um pouco e tente de novo.";
  const minutes = Math.ceil(retryAfterSeconds / 60);
  return `Muitas tentativas. Tente de novo em ${minutes} ${minutes === 1 ? "minuto" : "minutos"}.`;
}
