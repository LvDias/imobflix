# Members and roles (`/configuracoes/membros`, `/convite`)

Uses `access-shared.md`. Criteria 27, 42 to 46, 57. Most brokers work alone, so this page treats helpers as optional.

## Members page

- Back link "← Configurações". `h1`: "Membros". Text: "Quem ajuda você e o que cada pessoa pode fazer."
- Action "Convidar pessoa" (Titular and Administrador only; for the others it is not rendered).

**List "Pessoas na conta"**, Titular first, then by name: name, role `Badge` (`secondary`), "Você" on the person's own row. The e-mail appears only to Titular and Administrador.

**List "Convites pendentes"** (Titular and Administrador only): e-mail, role, "Expira em 28/12/2026" or "Expirado", buttons "Reenviar" and "Cancelar convite". The invitation only to create an account has "Para criar conta" † in place of the role and, also when expired, "Fica aqui até ser cancelado. Não sabemos avisar se já foi usado." †: the API never says that it was used, because that would tell whether the e-mail has an account.

### Roles, as explained on screen

| Role | Description |
|---|---|
| Titular | "Dono da conta. Acesso completo." |
| Administrador | "Gerencia a conta e os membros. Não vê o financeiro, a menos que o titular libere." |
| Corretor | "Trabalha com clientes, negócios e imóveis. Não vê o financeiro, a menos que o titular libere." |
| Financeiro | "Cuida das finanças da conta." |
| Assistente | "Apoia o dia a dia. Não vê o financeiro." |

"Titular" is never offered in a role choice: there is one per account and no transfer in this phase.

### In an agency

Only Corretor and Administrador, in this order, in both role choices. Text of the page: "Sua equipe e o que cada pessoa pode fazer."; alone: "Convide os corretores da sua equipe." Until the departure of a broker exists (T6 of `../accounts-and-team.md`), "Ainda não é possível remover pessoas de uma imobiliária." takes the place of "Remover da conta".

The section "Regra da imobiliária" comes first on the page: `agency-rule.md`.

### Invite

A bottom `Sheet` at 360 px and a right one from md. Title "Convidar pessoa".

- "E-mail" (`type="email"`, `autocomplete="off"`) and a radio group "Papel" with the descriptions above, in the order Assistente, Financeiro, Corretor, Administrador. No role is preselected: "Escolha um papel."
- **Only to create an account of their own**, last in the same group and only in an individual account: "Criar a própria conta" †, "Não entra nesta conta e não vê nada dela. Você também não vê a conta que a pessoa criar." † It is sent as `own_account`, with no role. It is also how somebody new signs up while the sign-up is closed. When it is closed only for some accounts (`OWN_ACCOUNT_INVITERS`, in `../../ops/deploy.md`) and this one is not among them, the choice is not there, and under "Papel": "“Criar a própria conta” não aparece porque o cadastro está fechado e só algumas contas podem fazer esse convite." † Who still had it on the screen, or resends one sent before, reads: "Com o cadastro fechado, esta conta não convida alguém para criar a própria conta." †
- Button "Enviar convite" / "Enviando…". Text: "O convite vale por 7 dias."
- Success: toast "Convite enviado para {e-mail}." **The same whether or not that e-mail has a login.** The invitation only to create an account adds "Avise a pessoa: o e-mail não diz quem convidou." †, and stays until it is closed: without that warning the e-mail looks like a fraud.
  It leaves when the person loses a permission or changes role. **Limit:** when the answer arrives after that, the toast shows all the same, with the e-mail that the person has just typed.
- Already a member of this account: "Esta pessoa já é membro da conta." Already invited: "Já existe um convite pendente para este e-mail." Both are already visible in the lists above, so nothing leaks.
- **An answer that does not come, or a 5xx:** the invitation may have gone. In the sheet: "Não deu para confirmar se o convite foi enviado. Toque de novo em Enviar convite: se ele já existir, a tela avisa." (without an answer, "Verifique sua conexão e toque de novo em Enviar convite: se ele já existir, a tela avisa."); with the sheet or the page left behind: "O envio de “Convidar pessoa” pode ter sido salvo. Confira nos convites pendentes antes de repetir." The list is read again. Repeating never sends a second e-mail: it says that the invitation is pending. When the API answers that the e-mail did not go (`external_service_error`), the invitation was undone, and it is a failure like any other.

### Change role, finance access, remove

Each row has a "Gerenciar" button that opens a `Sheet` titled with the person's name. It is not rendered on the person's own row, on the Titular's row, or for someone without permission.

- Radio group "Papel" + "Salvar". Text: "A mudança vale imediatamente." Toast: "Papel alterado."
- Checkbox "Pode ver o financeiro", **only for the Titular**, only for Administrador and Corretor, unticked by default. Saved with the same button.
- **The role or the finance access changed on another device while the sheet was open:** "Salvar" changes nothing and shows the shared copy of the 409, with "Recarregar", which closes the sheet and reads the list again.
- "Remover da conta" (destructive), after a border. `ConfirmDialog`: "Remover {nome}?", "A pessoa perde o acesso imediatamente. O que ela registrou continua na conta.", buttons "Cancelar" and "Remover membro". Toast: "{nome} não faz mais parte da conta."
- "Cancelar convite": `ConfirmDialog` "Cancelar o convite?", "O link enviado para {e-mail} deixará de funcionar.", buttons "Voltar" and "Cancelar convite". Without a clear answer: "Não deu para confirmar se o convite para {e-mail} foi cancelado. Confira em Convites pendentes: se ele ainda estiver lá, cancele de novo. Se saiu, veja em Pessoas na conta se a pessoa entrou." †, because an accepted invitation also leaves the list (the last sentence is not said of an invitation to create an own account, which never opens this one), in a notice that stays until "Fechar" until the same action on that invitation has an answer, or until the access of the person changes, because it has an e-mail.
- "Reenviar": toast "Convite reenviado. O link anterior não vale mais." The e-mail did not go (`external_service_error`): "O e-mail não foi enviado e o link anterior não vale mais. Reenvie o convite." Without a clear answer: "Não deu para confirmar se o convite para {e-mail} foi reenviado. Confira em Convites pendentes se a validade mudou e, antes de repetir, pergunte se o e-mail chegou." †, in the same kind of notice. A new date says that the link is another one, not that the e-mail went, and the day shown is the same when it was sent and resent on the same day.
- **Changing a role or removing a person, with the answer lost:** "Não deu para confirmar se a mudança foi feita. Confira em Membros antes de repetir." †, and the list is read again.
- "Reenviar" and "Cancelar convite" say their answer also to whoever already left the page.

### Layout

- **Order:** the rule (agency), "Pessoas na conta", "Convites pendentes", then "Quem saiu" and "Sair da imobiliária".
- **360 px:** cards. Name and badge on the first line; below, the e-mail (`break-all`) with "Gerenciar" beside it, under it with large text. An invitation has its two buttons side by side, one under the other when they do not fit. Every button is 44 px tall.
- **≥ md:** a `Table` per list: "Nome", "E-mail", "Papel", and actions.
- Shared pagination on each list, 20 per page.

### States

- **Loading:** 5 skeleton rows.
- **Only the Titular:** under the row, icon `Users`, "Só você por aqui", "Se alguém ajuda você no dia a dia ou nas finanças, convide para a conta.", button "Convidar pessoa". No pending invitations: that section is not rendered.
- **Load error:** shared error state per list.
- **403 on an action:** shared copy; the list reloads. **404 (already removed):** "Esta pessoa já não faz parte da conta.", and the list reloads. **409, 429:** shared copy.

## Accept an invitation (`/convite`)

Access layout. Opening the link accepts nothing.

| Situation | Content |
|---|---|
| Not signed in | `h1` "Convite para {conta}". "O convite é para o papel de {papel}. Entre ou faça seu cadastro com o e-mail que recebeu o convite." Buttons "Entrar" and "Fazer cadastro"; both lead back here |
| Only to create an account (`own_account`), not signed in | `h1` "Convite para criar a sua conta" †. "Faça seu cadastro com o e-mail que recebeu o convite." † "A conta é só sua: quem convidou não vê o que você cadastra, e você não vê nada da conta de quem convidou." † Buttons "Fazer cadastro" and, second, "Entrar". It never names who invited |
| Not signed in, either kind, with a sign-up in progress in this browser | Below the buttons, which it would push down as it arrives, "Você tem um cadastro em andamento." and "Continuar de onde parei", to `/cadastro/verificacao`: who opened the link inside the e-mail app may have to close that page to read the code |
| The same, signed in, right e-mail | Same `h1`. There is nothing to accept, and "Aceitar convite" never shows. Without any account: the text above and "Criar minha conta" †, to `/criar-conta?convite=conta`. In somebody else's account only: "Criar conta individual" and "Agora não". With an individual account of their own: "Você já tem a sua conta no Imobflix. Não precisa fazer mais nada." † and "Ir para o Início". Every button forgets the invitation first; if that fails, the page stays and says why |
| Signed in, right e-mail | `h1` "Convite para {conta}", "Você terá o papel de {papel}.", the role's description. For an individual account, also: "Quem tem acesso a clientes nesta conta vê todos eles, inclusive os que você cadastrar. Se você sair, todos continuam na conta." For an agency, the rule to accept: `agency-rule.md`. Buttons "Aceitar convite" and "Agora não" |
| Signed in, other e-mail | "Este convite foi enviado para outro e-mail. Saia e entre com o e-mail que recebeu o convite." Button "Sair". It does not show which e-mail |
| "Aceitar convite" without an answer, or a 5xx | "Não deu para confirmar se o convite foi aceito. Toque de novo em Aceitar convite: se já foi, avisamos aqui." † |
| Already in this account, **only when accepting** | "Você já participa desta conta. Ela aparece na sua lista de contas.", and "Ir para o Início" in place of the buttons. The inviter is not told |
| Opening the link of an invitation this person has already accepted, while still in the account | `h1` "Você já aceitou este convite", "Você já participa da conta, e ela aparece na sua lista.", button "Ir para o Início" |
| Another invitation was opened in this browser since the page was read (409 `invitation_changed`) | The page becomes that invitation, with the rule unticked, and nothing is done by itself. Alert under the description of the role, focused: "Nada foi aceito. Você abriu outro convite neste navegador, e esta página agora mostra o da conta {conta}. Para aceitar o anterior, abra o link dele de novo." "Agora não" reads the kept invitation first: when it is another one, "Nada foi recusado." and "Para recusar o anterior", and it is not forgotten |
| The same, but the other invitation was already accepted, no longer works or is for another e-mail | It is not answered here, and the page speaks of the first: `h1` "Nada foi aceito", "Você abriu outro convite neste navegador. Para aceitar o da conta {conta}, abra o link dele de novo.", "Ir para o Início". After "Agora não": "Nada foi recusado" and "recusar" |
| Expired, cancelled, used by someone else or invalid | "Este convite não vale mais", "Peça um novo a quem convidou você." One text for all. Signed in, "Ir para o Início" too: whoever stopped before creating the account gets there. Not signed in: "Já fez seu cadastro? Entre com seu e-mail e senha." † and "Entrar", because the e-mail of the invitation may be the only one the person has with the address of the site |
| Loading / error | skeleton / shared error state |

After accepting, every role goes to `/`, toast "Agora você participa da conta {conta}." While the person sees no customer there, Início has "Complete seu perfil quando puder". Limit: where they already see customers, as in an individual account in use, Início does not invite to the profile; what is missing shows in Configurações. Nor does it for Financeiro, a role that sees no customers. Who already had an account keeps it active and gets the result of "Another account" in `workspace-creation.md`, with "Convite aceito", "Você já participa da conta, e ela aparece na sua lista." and "Conta do convite".

## Keyboard and screen readers

- Buttons name the target: "Gerenciar Ana Souza", "Reenviar convite para ana@exemplo.com".
- Sheets trap focus and close with Esc; focus returns to the trigger. After a removal, focus goes to the list heading.
- Tables have a visually hidden `<caption>`; the actions column has the hidden header "Ações".
