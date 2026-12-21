import { requiredField } from "./messages";

export const passwordRules = [
  {
    label: "Pelo menos 10 caracteres",
    error: "Use pelo menos 10 caracteres.",
    isMet: (password: string) => [...password].length >= 10,
  },
  {
    label: "Pelo menos um caractere especial, como ! @ # ?",
    error: "Inclua pelo menos um caractere especial, como ! @ # ?",
    isMet: (password: string) => /[^\p{L}\p{M}\p{N}\s]/u.test(password),
  },
];

export function passwordError(password: string) {
  if (!password) return requiredField;
  if ([...password].length > 128) return "Use no máximo 128 caracteres.";
  return passwordRules.find((rule) => !rule.isMet(password))?.error;
}
