type SignUpDraft = { name: string; email: string; phone: string };

let draft: SignUpDraft = { name: "", email: "", phone: "" };

export const readSignUpDraft = () => draft;

export function saveSignUpDraft(changes: Partial<SignUpDraft>) {
  draft = { ...draft, ...changes };
}
