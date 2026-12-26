// Each text opens with what to do: who reads it may be afraid of losing the account.
// What the person asked for: the two steps on or off.
export type Asked = "on" | "off";

export const unsureText: Record<Asked, string> = {
  on: "Não apague o Imobflix do aplicativo autenticador: ele pode ser necessário para entrar. Não deu para confirmar se a verificação foi ativada. Toque em Conferir de novo.",
  off: "Não apague ainda o Imobflix do aplicativo autenticador: não deu para confirmar se a verificação foi desativada. Toque em Conferir de novo. Até lá, só a senha pode estar protegendo sua conta.",
};

// Read now, and still as before: the request may be on its way.
export const stillText: Record<Asked, string> = {
  on: "Toque de novo em Ativar verificação, com o código que o aplicativo mostra agora. A verificação ainda aparece desativada.",
  off: "Tente de novo. Se usou o aplicativo, digite o código que ele mostra agora. A verificação ainda aparece ativada.",
};

export type IsOnNow = (asked: Asked) => Promise<boolean | undefined>;
