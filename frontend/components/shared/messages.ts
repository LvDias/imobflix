export const requiredField = "Preencha este campo.";
export const submitFailed = "Não foi possível concluir. Verifique sua conexão e tente de novo.";
export const actionForbidden = "Você não tem permissão para fazer isso.";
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
