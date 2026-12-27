"use client";

import { useQuery } from "@tanstack/react-query";
import { CircleCheck, Monitor, Smartphone } from "lucide-react";
import { usePathname, useRouter } from "next/navigation";
import { Dialog } from "radix-ui";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText, isStale } from "@/components/shared/failure-text";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { inDoubt } from "@/components/shared/in-doubt";
import { isStillInDoubt, sayDoubt } from "@/components/shared/lasting-notice";
import { changeNotSaved } from "@/components/shared/messages";
import { leaveFirstPage } from "@/components/shared/page-title";
import { SaveFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { useMediaQuery } from "@/lib/use-media-query";
import { doubt, maybeChanged, mySiteQuery, templatesQuery, useChangeLook, type ReadyLook } from "../templates/api";
import { readPreviewAddress } from "./address";
import { PhoneFrame } from "./phone-frame";

const devices = [
  { isPhone: true, label: "Celular", Icon: Smartphone },
  { isPhone: false, label: "Computador", Icon: Monitor },
];

const target = "h-11 md:h-9";

function UseTemplate({ ready, barRef, onDone }: { ready: ReadyLook; barRef: React.RefObject<HTMLElement | null>; onDone: () => void }) {
  const { data: site, refetch } = useQuery(mySiteQuery);
  const { mutateAsync, isPending, error, reset } = useChangeLook();
  const isShown = useRef(false);
  useEffect(() => {
    isShown.current = true;
    return () => {
      isShown.current = false;
    };
  }, []);

  if (!site) return null;
  if (site.look.from.ready === ready && !isPending && !error) {
    return (
      <p className="flex items-center gap-1.5 text-sm">
        <CircleCheck className="size-4 shrink-0 text-success" aria-hidden />
        No seu site
      </p>
    );
  }

  const change = async () => {
    if (isPending) return;
    try {
      await mutateAsync({ version: site.version, ready });
      if (isShown.current) onDone();
    } catch (failure) {
      if (!(failure instanceof Error)) throw failure;
      if (isUnconfirmed(failure)) inDoubt.add(doubt);
      // Here the bar says it.
      if (isShown.current) return;
      if (isUnconfirmed(failure) || isStillInDoubt(failure, doubt)) sayDoubt(doubt, maybeChanged);
      else toast.error(isStale(failure) ? changeNotSaved : failureText(failure));
    }
  };
  const button = (
    <Button className={`${target} aria-disabled:opacity-50`} aria-disabled={isPending}>
      {isPending ? "Trocando…" : "Usar no meu site"}
    </Button>
  );
  return (
    <>
      {site.state === "on" && !isPending ? (
        <ConfirmDialog
          trigger={button}
          title="Usar este modelo agora?"
          description="O seu site está no ar e muda para quem abrir a partir de agora. Seus textos e imóveis ficam iguais."
          confirmLabel="Usar agora"
          destructive={false}
          onConfirm={() => void change()}
          headingRef={barRef}
        />
      ) : (
        <Button className={`${target} aria-disabled:opacity-50`} aria-disabled={isPending} onClick={() => void change()}>
          {button.props.children}
        </Button>
      )}
      {error && (
        <div className="order-last basis-full">
          <SaveFailure
            error={error}
            // The try without an answer may be what changed it.
            staleText={isStillInDoubt(error, doubt) ? maybeChanged : undefined}
            unconfirmed={maybeChanged}
            keepsTyped="O modelo que você está vendo continua escolhido."
            onReload={async () => {
              await refetch({ throwOnError: true });
              reset();
              barRef.current?.focus();
            }}
          />
        </div>
      )}
    </>
  );
}

// Over the whole screen, and not a page without the menu: the notices and what was read stay the same on both sides.
export function PreviewShell({ children }: { children: React.ReactNode }) {
  const router = useRouter();
  const pathname = usePathname();
  const { ready, path } = readPreviewAddress(pathname);
  const isWide = useMediaQuery("(min-width: 1024px)");
  const [asksPhone, setAsksPhone] = useState(false);
  const isPhone = isWide && asksPhone;
  const bar = useRef<HTMLDivElement>(null);
  const pages = useRef<HTMLDivElement>(null);
  const { data: templates } = useQuery(templatesQuery);
  const name = templates?.find(({ look }) => look.from.ready === ready)?.name;
  // It may be the first page of its tab.
  const close = () => {
    leaveFirstPage();
    router.push(ready ? "/meu-site/modelos" : "/meu-site");
  };

  // Each page of the site begins at its top.
  useEffect(() => {
    if (pages.current) pages.current.scrollTop = 0;
    pages.current?.querySelector("iframe")?.contentWindow?.scrollTo(0, 0);
  }, [path]);

  // What the browser would do by itself opens another document, and never inside the frame of the phone.
  const follow = (event: React.MouseEvent) => {
    if (event.defaultPrevented || event.button || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    const link = (event.target as Element).closest("a");
    const href = link?.getAttribute("href");
    // An e-mail is not a page: the router would wait for it, and stop the whole app.
    if (!href || link?.target || !/^[/#]/.test(href)) return;
    event.preventDefault();
    if (!href.startsWith("#")) return router.push(href);
    // Only in the site: the page behind it has the same "conteudo".
    const place = event.currentTarget.querySelector<HTMLElement>(href);
    place?.focus();
    place?.scrollIntoView();
  };
  const search = (event: React.FormEvent) => {
    const form = event.target as HTMLFormElement;
    const action = form.getAttribute("action");
    if (event.defaultPrevented || !action) return;
    event.preventDefault();
    const asked = [...new FormData(form)].filter((field): field is [string, string] => typeof field[1] === "string");
    router.push(`${action}?${new URLSearchParams(asked)}`);
  };

  const site = (
    <div
      className="contents"
      onClick={follow}
      onSubmit={search}
      // The dialog would take a Tab inside the frame as one at its end.
      onKeyDown={(event) => {
        if (isPhone && event.key === "Tab") event.stopPropagation();
      }}
    >
      {children}
    </div>
  );

  return (
    <Dialog.Root open onOpenChange={close}>
      <Dialog.Portal>
        <Dialog.Content
          aria-describedby={undefined}
          onOpenAutoFocus={(event) => {
            event.preventDefault();
            bar.current?.focus();
          }}
          // The page that shows next says where it goes.
          onCloseAutoFocus={(event) => event.preventDefault()}
          onInteractOutside={(event) => event.preventDefault()}
          className="fixed inset-0 z-50 flex flex-col bg-background outline-none"
        >
          <div
            ref={bar}
            tabIndex={-1}
            role="group"
            aria-labelledby="titulo-da-previa"
            className="flex max-h-[50dvh] shrink-0 flex-wrap items-center gap-x-4 gap-y-2 overflow-y-auto border-b px-4 py-2 outline-none"
          >
            <Dialog.Title id="titulo-da-previa" asChild>
              <p className="min-w-0 flex-[1_1_16rem] text-sm font-semibold">
                {ready ? `Prévia${name ? `: ${name}` : ""}. Só você vê.` : "Prévia. Só você vê esta página."}
              </p>
            </Dialog.Title>
            {isWide && (
              <div role="group" aria-label="Tamanho da tela" className="flex">
                {devices.map(({ isPhone: isThis, label, Icon }) => (
                  <Button
                    key={label}
                    variant={isPhone === isThis ? "secondary" : "ghost"}
                    aria-pressed={isPhone === isThis}
                    className={target}
                    onClick={() => setAsksPhone(isThis)}
                  >
                    <Icon aria-hidden />
                    {label}
                  </Button>
                ))}
              </div>
            )}
            {ready && <UseTemplate key={ready} ready={ready} barRef={bar} onDone={close} />}
            <Button variant="outline" className={target} onClick={close}>
              {ready ? "Fechar" : "Voltar para Meu site"}
            </Button>
          </div>
          <div ref={pages} className="min-h-0 flex-1 overflow-y-auto">
            {isPhone ? (
              <div className="h-full bg-muted p-4">
                <PhoneFrame>{site}</PhoneFrame>
              </div>
            ) : (
              site
            )}
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
