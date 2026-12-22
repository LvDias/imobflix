"use client";

import Link from "next/link";
import { useEffect, useRef } from "react";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { PageHeader } from "@/components/shared/page-header";
import { formatPhone } from "@/components/shared/phone-field";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { replaceDocument, SignUpError } from "../api/session";
import { useAccountEntry } from "../api/use-account-entry";
import { useCurrentSignUp, type SignUp } from "../api/use-sign-up";
import { ChannelSection } from "./channel-section";
import { FreshOnReturn } from "./fresh-on-return";
import { linkClass } from "./link-class";
import { saveSignUpDraft } from "./sign-up-draft";

export function VerificationPage() {
  return (
    <FreshOnReturn>
      <VerificationContent />
    </FreshOnReturn>
  );
}

function VerificationContent() {
  const { data: signUp, error, isFetching, refetch } = useCurrentSignUp();
  const ended = error instanceof SignUpError && error.status === 401;
  const confirmed = signUp?.email.state === "confirmed" && signUp.phone.state === "confirmed";
  const entry = useAccountEntry(ended || confirmed);
  const finished = signUp !== undefined && (ended || confirmed);
  const path = entry.isFetching ? undefined : (entry.data ?? (entry.isSuccess && finished ? "/entrar" : undefined));

  useEffect(() => {
    if (path) replaceDocument(path);
  }, [path]);

  if (ended && entry.isSuccess && !entry.isFetching && !path) return <NoSignUp />;

  return (
    <div className="space-y-6">
      <PageHeader
        title="Confirme seu e-mail e seu celular"
        description="Enviamos um código diferente para cada um. Cada código vale por 10 minutos."
      />
      {entry.error ? (
        <ErrorState
          title="Não foi possível abrir sua conta"
          description="Verifique sua conexão e tente de novo."
          onRetry={() => void entry.refetch()}
          retrying={entry.isFetching}
        />
      ) : signUp ? (
        <>
          <p role="status" className={confirmed ? "text-sm" : "sr-only"}>
            {confirmed && "Tudo certo. Abrindo sua conta…"}
          </p>
          <Channels signUp={signUp} />
        </>
      ) : error && !ended ? (
        <ErrorState
          description="Verifique sua conexão e tente de novo."
          onRetry={() => void refetch()}
          retrying={isFetching}
        />
      ) : (
        <VerificationSkeleton />
      )}
    </div>
  );
}

function Channels({ signUp }: { signUp: SignUp }) {
  const emailCode = useRef<HTMLInputElement>(null);
  const phoneCode = useRef<HTMLInputElement>(null);
  return (
    <>
      <ChannelSection
        channel="email"
        status={signUp.email}
        codeRef={emailCode}
        onConfirmed={() => phoneCode.current?.focus()}
      />
      <ChannelSection
        channel="phone"
        status={signUp.phone}
        codeRef={phoneCode}
        onConfirmed={() => emailCode.current?.focus()}
      />
      <div className="space-y-2 border-t pt-6 text-sm">
        <p>
          Não recebeu? Confira o spam e se os dados estão certos. Se você já tem cadastro,{" "}
          <Link href="/entrar" className={linkClass}>
            entre
          </Link>{" "}
          ou{" "}
          <Link href="/recuperar-senha" className={linkClass}>
            recupere sua senha
          </Link>
          .
        </p>
        {signUp.email.state !== "confirmed" && (
          <Link
            href="/cadastro"
            className={`inline-flex min-h-11 items-center ${linkClass}`}
            onClick={() =>
              saveSignUpDraft({ email: signUp.email.address, phone: formatPhone(signUp.phone.address) })
            }
          >
            Corrigir meus dados
          </Link>
        )}
      </div>
    </>
  );
}

function NoSignUp() {
  return (
    <div className="space-y-6">
      <PageHeader
        title="Nenhum cadastro em andamento"
        description="Comece de novo ou entre, se já tiver cadastro."
      />
      <div className="flex flex-col gap-2 md:flex-row">
        <Button asChild className="h-11 md:flex-1">
          <Link href="/cadastro">Fazer cadastro</Link>
        </Button>
        <Button asChild variant="outline" className="h-11 md:flex-1">
          <Link href="/entrar">Entrar</Link>
        </Button>
      </div>
    </div>
  );
}

function VerificationSkeleton() {
  return (
    <Delayed>
      <div aria-busy="true" className="space-y-6">
        <span className="sr-only">Carregando…</span>
        <Skeleton className="h-56 w-full" />
        <Skeleton className="h-64 w-full" />
      </div>
    </Delayed>
  );
}
