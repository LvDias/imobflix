// What the person asked for: the two steps on or off.
export type Asked = "on" | "off";

export const unsureText: Record<Asked, string> = {
  on: "Não deu para confirmar se a verificação foi ativada. Não apague o Imobflix do aplicativo autenticador: ele pode ser necessário para entrar. Confira aqui em Segurança.",
  off: "Não deu para confirmar se a verificação foi desativada. Até conferir, considere que só a senha protege sua conta.",
};

// Read now, and still as before: the request may be on its way.
export const stillText: Record<Asked, string> = {
  on: "Não deu para confirmar. No momento, a verificação aparece desativada. Toque de novo em Ativar verificação.",
  off: "Não deu para confirmar se a verificação foi desativada. No momento, ela aparece ativada. Tente de novo.",
};

export type IsOnNow = (asked: Asked) => Promise<boolean | undefined>;
