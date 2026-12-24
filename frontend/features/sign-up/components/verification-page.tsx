"use client";

import Link from "next/link";
import { useEffect, useRef } from "react";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { retryAdvice } from "@/components/shared/failure-text";
import { PageHeader } from "@/components/shared/page-header";
import { formatPhone } from "@/components/shared/phone-field";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { ApiError } from "@/lib/api/client";
import { replaceDocument, useCurrentUser } from "@/lib/session";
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
  const completed = signUp?.completed === true;
  const ended = error instanceof ApiError && error.status === 401;
  const confirmed = signUp?.email.state === "confirmed" && signUp.phone.state === "confirmed";

  useEffect(() => {
    if (completed) replaceDocument("/");
  }, [completed]);

  if (!completed && (ended || confirmed)) return <SessionCheck hadSignUp={signUp !== undefined} />;

  return (
    <div className="space-y-6">
      <VerificationHeader />
      {signUp ? (
        <>
          <p role="status" className={completed ? "text-sm" : "sr-only"}>
            {completed && "Tudo certo. Abrindo sua conta…"}
          </p>
          <Channels signUp={signUp} />
        </>
      ) : error ? (
        <ErrorState
          description={retryAdvice(error)}
          onRetry={() => void refetch()}
          retrying={isFetching}
        />
      ) : (
        <VerificationSkeleton />
      )}
    </div>
  );
}

function SessionCheck({ hadSignUp }: { hadSignUp: boolean }) {
  const { isSuccess, isFetching, error, refetch } = useCurrentUser();
  const signedOut = error instanceof ApiError && error.status === 401;
  const known = isSuccess ? "/" : signedOut && hadSignUp ? "/entrar" : undefined;
  const path = isFetching ? undefined : known;

  useEffect(() => {
    if (path) replaceDocument(path);
  }, [path]);

  if (signedOut && !hadSignUp) return <NoSignUp />;
  return (
    <div className="space-y-6">
      <VerificationHeader />
      {error && !signedOut ? (
        <ErrorState
          title="Não foi possível abrir sua conta"
          description={retryAdvice(error)}
          onRetry={() => void refetch()}
          retrying={isFetching}
        />
      ) : (
        <VerificationSkeleton />
      )}
    </div>
  );
}

function VerificationHeader() {
  return (
    <PageHeader
      title="Confirme seu e-mail e seu celular"
      description="Enviamos um código diferente para cada um. Cada código vale por 10 minutos."
    />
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
