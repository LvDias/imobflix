"use client";

import Link from "next/link";
import { useEffect, useState } from "react";
import { newAccounts, newAccountsFor } from "@/components/shared/account-kind";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { failureText, focusOnMount, isTermsOutdated, maybeDone, retryAdvice } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { PageHeader } from "@/components/shared/page-header";
import { SignOutButton } from "@/components/shared/sign-out";
import { TermsRefusal } from "@/components/shared/terms-watch";
import { useNewTermsFirst } from "@/components/shared/use-new-terms-first";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { ApiError } from "@/lib/api/client";
import { ownAccountPath, replaceDocument, signInPath, signOut, useCurrentUser } from "@/lib/session";
import {
  useAcceptInvitation,
  useDismissInvitation,
  useOpenedInvitation,
  isToJoin,
  type OpenedInvitation,
  type TeamInvitation,
} from "../api/use-opened-invitation";
import { ruleChanged } from "../api/use-agency-rule";
import { AccountReady } from "./account-ready";
import { roles } from "./roles";
import { RuleConsent, ruleChangedText, useRuleConsent } from "./rule-consent";

const invitationPath = "/convite";

function reloadOnNewLink() {
  if (window.location.hash) window.location.reload();
}

// continueSignUp: for who left the sign-up to read the code in the e-mail, and came back by the link of the invitation.
export function InvitationPage({ continueSignUp }: { continueSignUp?: React.ReactNode }) {
  const user = useCurrentUser();
  const signedOut = user.error instanceof ApiError && user.error.status === 401;
  const invitation = useOpenedInvitation(signedOut ? null : user.data?.id);
  const failed = signedOut || user.data ? invitation : user;
  // Only after the link was opened: the address of the page loses it.
  const termsFirst = useNewTermsFirst(!invitation.isPending, true);
  // The invitation asked about gave place to one that cannot be answered here: what the page says is about the first.
  const [undone, setUndone] = useState<{ answer: Answer; account: string }>();

  useEffect(() => {
    window.addEventListener("hashchange", reloadOnNewLink);
    return () => window.removeEventListener("hashchange", reloadOnNewLink);
  }, []);

  if (termsFirst) return null;
  if (undone) {
    return (
      <div key="undone" className="space-y-6">
        <PageHeader
          title={`Nada foi ${undone.answer}`}
          description={`Você abriu outro convite neste navegador. Para ${verbs[undone.answer]} o da conta ${undone.account}, abra o link dele de novo.`}
        />
        <Button className="h-11 w-full" onClick={() => replaceDocument("/")}>
          Ir para o Início
        </Button>
      </div>
    );
  }
  if (invitation.error instanceof ApiError && invitation.error.status === 404) {
    return (
      <div key="invalid" className="space-y-6">
        <PageHeader title="Este convite não vale mais" description="Peça um novo a quem convidou você." />
        {user.data && !signedOut && (
          <Button className="h-11 w-full" onClick={() => replaceDocument("/")}>
            Ir para o Início
          </Button>
        )}
        {signedOut && (
          <div className="space-y-3">
            <p className="text-sm">Já fez seu cadastro? Entre com seu e-mail e senha.</p>
            <Button asChild className="h-11 w-full">
              <Link href="/entrar">Entrar</Link>
            </Button>
          </div>
        )}
      </div>
    );
  }
  // The link of an invitation this person has already accepted.
  if (invitation.error instanceof ApiError && invitation.error.status === 409) {
    return (
      <div key="joined" className="space-y-6">
        <PageHeader title="Você já aceitou este convite" description="Você já participa da conta, e ela aparece na sua lista." />
        <Button className="h-11 w-full" onClick={() => replaceDocument("/")}>
          Ir para o Início
        </Button>
      </div>
    );
  }
  if (invitation.data) {
    const opened = invitation.data;
    if (opened.viewer !== "recipient") {
      return (
        <div key={opened.viewer} className="space-y-6">
          {opened.viewer === "signed_out" ? (
            <SignedOut invitation={opened} continueSignUp={continueSignUp} />
          ) : (
            <OtherEmail invitation={opened} />
          )}
        </div>
      );
    }
    return (
      <div key={`recipient-${opened.kind}`} className="space-y-6">
        {isToJoin(opened) ? (
          <Recipient
            invitation={opened}
            onChanged={() => invitation.refetch()}
            onUndone={(answer) => setUndone({ answer, account: opened.workspace_name })}
          />
        ) : (
          <OwnAccount invitation={opened} />
        )}
      </div>
    );
  }
  if (failed.error) {
    return (
      <div key="error" className="space-y-6">
        <PageHeader title="Convite" />
        <ErrorState
          description={retryAdvice(failed.error)}
          onRetry={() => void failed.refetch()}
          retrying={failed.isFetching}
        />
      </div>
    );
  }
  return (
    <Delayed>
      <div aria-busy="true" className="space-y-6">
        <span className="sr-only">Carregando…</span>
        <Skeleton className="h-8 w-48" />
        <Skeleton className="h-11 w-full" />
        <Skeleton className="h-11 w-full" />
      </div>
    </Delayed>
  );
}

type Answer = "aceito" | "recusado";
const verbs = { aceito: "aceitar", recusado: "recusar" };

const titleOf = (invitation: OpenedInvitation) =>
  isToJoin(invitation) ? `Convite para ${invitation.workspace_name}` : "Convite para criar a sua conta";

type RecipientProps = {
  invitation: TeamInvitation;
  onChanged: () => Promise<{ data?: OpenedInvitation; error: Error | null }>;
  onUndone: (answer: Answer) => void;
};

const conflictCode = (error: unknown) =>
  error instanceof ApiError && error.status === 409 ? (error.detail?.code ?? "conflict") : undefined;

const apartText = "A conta é só sua: quem convidou não vê o que você cadastra, e você não vê nada da conta de quem convidou.";

function SignedOut({ invitation, continueSignUp }: { invitation: OpenedInvitation; continueSignUp: React.ReactNode }) {
  if (!isToJoin(invitation)) {
    return (
      <>
        <PageHeader title={titleOf(invitation)} description="Faça seu cadastro com o e-mail que recebeu o convite." />
        <p className="text-sm">{apartText}</p>
        <div className="space-y-3">
          <Button asChild className="h-11 w-full">
            <Link href="/cadastro">Fazer cadastro</Link>
          </Button>
          <Button asChild variant="outline" className="h-11 w-full">
            <Link href={signInPath({ returnTo: invitationPath })}>Entrar</Link>
          </Button>
        </div>
        {continueSignUp}
      </>
    );
  }
  return (
    <>
      <PageHeader
        title={titleOf(invitation)}
        description={`O convite é para o papel de ${roles[invitation.role].label}. Entre ou faça seu cadastro com o e-mail que recebeu o convite.`}
      />
      <div className="space-y-3">
        <Button asChild className="h-11 w-full">
          <Link href={signInPath({ returnTo: invitationPath })}>Entrar</Link>
        </Button>
        <Button asChild variant="outline" className="h-11 w-full">
          <Link href="/cadastro">Fazer cadastro</Link>
        </Button>
      </div>
      {continueSignUp}
    </>
  );
}

function OtherEmail({ invitation }: { invitation: OpenedInvitation }) {
  return (
    <>
      <PageHeader
        title={titleOf(invitation)}
        description="Este convite foi enviado para outro e-mail. Saia e entre com o e-mail que recebeu o convite."
      />
      <SignOutButton onSignOut={signOut} leaveTo={signInPath({ returnTo: invitationPath })} />
    </>
  );
}

// There is nothing to accept. Whatever the person chooses, the invitation is forgotten first.
function OwnAccount({ invitation }: { invitation: OpenedInvitation }) {
  const { data: user } = useCurrentUser();
  const dismiss = useDismissInvitation();
  const [left, setLeft] = useState(false);
  const isFirst = !user?.workspace && !user?.workspaces?.length;
  const path = isFirst
    ? ownAccountPath
    : user && newAccountsFor(user).includes("individual")
      ? newAccounts.individual.path
      : undefined;
  const goTo = (next: string) => {
    if (left || dismiss.isPending) return;
    // Not the callbacks of mutate: another invitation opened in this browser takes this component off the screen.
    void dismiss.mutateAsync(invitation.id).then(
      () => {
        setLeft(true);
        replaceDocument(next);
      },
      () => {},
    );
  };
  const busy = left || dismiss.isPending;
  return (
    <>
      <PageHeader
        title={titleOf(invitation)}
        description={path ? apartText : "Você já tem a sua conta no Imobflix. Não precisa fazer mais nada."}
      />
      {dismiss.error && <FormAlert>{failureText(dismiss.error)}</FormAlert>}
      <div className="space-y-3">
        {path && (
          <Button className="h-11 w-full" aria-disabled={busy} onClick={() => goTo(path)}>
            {isFirst ? "Criar minha conta" : newAccounts.individual.label}
          </Button>
        )}
        {!isFirst && (
          <Button variant={path ? "outline" : "default"} className="h-11 w-full" aria-disabled={busy} onClick={() => goTo("/")}>
            {path ? "Agora não" : "Ir para o Início"}
          </Button>
        )}
      </div>
    </>
  );
}

function Recipient({ invitation, onChanged, onUndone }: RecipientProps) {
  const { data: user, refetch } = useCurrentUser();
  const accept = useAcceptInvitation();
  const dismiss = useDismissInvitation();
  // Another invitation took the place of this one: what had been asked of the first was not done.
  const [notDone, setNotDone] = useState<Answer>();
  const [reading, setReading] = useState(false);
  const accepting = accept.isPending || accept.isSuccess || reading;
  const busy = accepting || dismiss.isPending || (dismiss.isSuccess && !dismiss.data);
  const code = conflictCode(accept.error);
  const joined = code !== undefined && code !== "refused" && code !== "invitation_changed";
  const error = reading ? null : (accept.error ?? dismiss.error);
  const consent = useRuleConsent(invitation.rule, invitation.id);

  // As the page opened: joining adds one, and a later read of the person would count it.
  const [hasOtherAccounts] = useState(Boolean(user?.workspace || user?.workspaces?.length));

  if (accept.data && hasOtherAccounts) {
    const { id, name, role } = accept.data;
    return (
      <AccountReady
        title="Convite aceito"
        description="Você já participa da conta, e ela aparece na sua lista."
        label="Conta do convite"
        account={{ id, name, role, kind: invitation.workspace_kind, is_suspended: false }}
        current={user?.workspaces?.find((account) => account.id === user.workspace?.id)}
      />
    );
  }

  const join = () => {
    if (busy) return;
    const answer = consent.answer();
    if (answer === null) return;
    dismiss.reset();
    setNotDone(undefined);
    accept.mutate({ invitation_id: invitation.id, rule: answer }, {
      onSuccess: ({ name }) => {
        if (hasOtherAccounts) return void refetch();
        replaceDocument("/", `Agora você participa da conta ${name}.`);
      },
      onError: async (failure) => {
        if (conflictCode(failure) === "invitation_changed") {
          setReading(true);
          const { data: other, error: unread } = await onChanged();
          setReading(false);
          if (unread) {
            const gone = unread instanceof ApiError && (unread.status === 404 || unread.status === 409);
            return gone ? onUndone("aceito") : undefined;
          }
          if (other?.viewer !== "recipient" || !isToJoin(other)) return onUndone("aceito");
          accept.reset();
          return setNotDone("aceito");
        }
        if (isTermsOutdated(failure)) return;
        if (ruleChanged(failure)) consent.untick();
        if (ruleChanged(failure) || (failure instanceof ApiError && (failure.status === 403 || failure.status === 404))) {
          void onChanged();
        }
      },
    });
  };
  const leave = () => {
    if (busy) return;
    accept.reset();
    setNotDone(undefined);
    // Not the callbacks of mutate: an invitation to another e-mail takes this component off the screen.
    void dismiss.mutateAsync(invitation.id).then(
      (other) => {
        if (!other) replaceDocument("/");
        else if (other.viewer === "recipient" && isToJoin(other)) setNotDone("recusado");
        else onUndone("recusado");
      },
      () => {},
    );
  };

  return (
    <>
      <PageHeader
        title={titleOf(invitation)}
        description={`Você terá o papel de ${roles[invitation.role].label}.`}
      />
      <p className="text-sm">{roles[invitation.role].description}</p>
      {invitation.workspace_kind === "individual" && (
        <p className="text-sm">
          Quem tem acesso a clientes nesta conta vê todos eles, inclusive os que você cadastrar. Se você sair, todos
          continuam na conta.
        </p>
      )}
      {notDone ? (
        <div key={invitation.id} ref={focusOnMount} tabIndex={-1} className="wrap-anywhere">
          <FormAlert>
            Nada foi {notDone}. Você abriu outro convite neste navegador, e esta página agora mostra o da conta{" "}
            {invitation.workspace_name}. Para {verbs[notDone]} o anterior, abra o link
            dele de novo.
          </FormAlert>
        </div>
      ) : (
        (consent.changed || ruleChanged(error)) && (
          <div key={accept.submittedAt} ref={focusOnMount} tabIndex={-1}>
            <FormAlert>{ruleChangedText}</FormAlert>
          </div>
        )
      )}
      {invitation.rule && (
        <RuleConsent terms={invitation.rule} missingText="Marque a caixa para aceitar o convite." box={consent.box} />
      )}
      {isTermsOutdated(error) && <TermsRefusal />}
      {error && !ruleChanged(error) && !isTermsOutdated(error) && (
        <FormAlert>
          {joined
            ? "Você já participa desta conta. Ela aparece na sua lista de contas."
            : accept.error && isUnconfirmed(accept.error)
              ? maybeDone(error, "o convite foi aceito", "toque de novo em Aceitar convite: se já foi, avisamos aqui")
              : failureText(error)}
        </FormAlert>
      )}
      {joined ? (
        <Button ref={focusOnMount} className="h-11 w-full" onClick={() => replaceDocument("/")}>
          Ir para o Início
        </Button>
      ) : (
        <div className="space-y-3">
          {consent.readable && (
            <Button className="h-11 w-full" aria-disabled={busy} onClick={join}>
              {accepting ? "Aceitando…" : "Aceitar convite"}
            </Button>
          )}
          <Button variant="outline" className="h-11 w-full" aria-disabled={busy} onClick={leave}>
            Agora não
          </Button>
        </div>
      )}
    </>
  );
}
