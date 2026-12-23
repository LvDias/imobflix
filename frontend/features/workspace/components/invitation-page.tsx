"use client";

import Link from "next/link";
import { useEffect } from "react";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { failureText } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { PageHeader } from "@/components/shared/page-header";
import { SignOutButton } from "@/components/shared/sign-out";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { ApiError } from "@/lib/api/client";
import { replaceDocument, signInPath, signOut, useCurrentUser } from "@/lib/session";
import {
  useAcceptInvitation,
  useDismissInvitation,
  useOpenedInvitation,
  type OpenedInvitation,
} from "../api/use-opened-invitation";
import { profilePath } from "./profile-path";
import { roles } from "./roles";

const invitationPath = "/convite";

function reloadOnNewLink() {
  if (window.location.hash) window.location.reload();
}

export function InvitationPage() {
  const user = useCurrentUser();
  const signedOut = user.error instanceof ApiError && user.error.status === 401;
  const invitation = useOpenedInvitation(signedOut ? null : user.data?.id);
  const failed = signedOut || user.data ? invitation : user;

  useEffect(() => {
    window.addEventListener("hashchange", reloadOnNewLink);
    return () => window.removeEventListener("hashchange", reloadOnNewLink);
  }, []);

  if (invitation.error instanceof ApiError && invitation.error.status === 404) {
    return (
      <PageHeader
        key="invalid"
        title="Este convite não vale mais"
        description="Peça um novo a quem convidou você."
      />
    );
  }
  if (invitation.data) {
    const Content = { signed_out: SignedOut, recipient: Recipient, other_email: OtherEmail }[invitation.data.viewer];
    return (
      <div key={invitation.data.viewer} className="space-y-6">
        <Content invitation={invitation.data} onChanged={() => void invitation.refetch()} />
      </div>
    );
  }
  if (failed.error) {
    return (
      <div key="error" className="space-y-6">
        <PageHeader title="Convite" />
        <ErrorState
          description="Verifique sua conexão e tente novamente."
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

type ContentProps = { invitation: OpenedInvitation; onChanged: () => void };

function SignedOut({ invitation }: ContentProps) {
  return (
    <>
      <PageHeader
        title={`Convite para ${invitation.workspace_name}`}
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
    </>
  );
}

function OtherEmail({ invitation }: ContentProps) {
  return (
    <>
      <PageHeader
        title={`Convite para ${invitation.workspace_name}`}
        description="Este convite foi enviado para outro e-mail. Saia e entre com o e-mail que recebeu o convite."
      />
      <SignOutButton onSignOut={signOut} leaveTo={signInPath({ returnTo: invitationPath })} />
    </>
  );
}

function Recipient({ invitation, onChanged }: ContentProps) {
  const accept = useAcceptInvitation();
  const dismiss = useDismissInvitation();
  const busy = accept.isPending || accept.isSuccess || dismiss.isPending || dismiss.isSuccess;
  const status = accept.error instanceof ApiError ? accept.error.status : undefined;
  const error = accept.error ?? dismiss.error;

  const join = () => {
    if (busy) return;
    dismiss.reset();
    accept.mutate(undefined, {
      onSuccess: ({ name, role }) =>
        replaceDocument(role === "broker" ? profilePath : "/", `Agora você participa da conta ${name}.`),
      onError: (failure) => {
        if (failure instanceof ApiError && (failure.status === 403 || failure.status === 404)) onChanged();
      },
    });
  };
  const leave = () => {
    if (busy) return;
    accept.reset();
    dismiss.mutate(undefined, { onSuccess: () => replaceDocument("/") });
  };

  return (
    <>
      <PageHeader
        title={`Convite para ${invitation.workspace_name}`}
        description={`Você terá o papel de ${roles[invitation.role].label}.`}
      />
      <p className="text-sm">{roles[invitation.role].description}</p>
      {invitation.workspace_kind === "individual" && (
        <p className="text-sm">
          Quem tem acesso a clientes nesta conta vê todos eles, inclusive os que você cadastrar. Se você sair, todos
          continuam na conta.
        </p>
      )}
      {error && (
        <FormAlert>
          {status === 409
            ? "Você já participa de uma conta. Por enquanto, cada pessoa pode participar de uma só."
            : failureText(error)}
        </FormAlert>
      )}
      <div className="space-y-3">
        <Button className="h-11 w-full" aria-disabled={busy} onClick={join}>
          {accept.isPending || accept.isSuccess ? "Aceitando…" : "Aceitar convite"}
        </Button>
        <Button variant="outline" className="h-11 w-full" aria-disabled={busy} onClick={leave}>
          Agora não
        </Button>
      </div>
    </>
  );
}
