"use client";

import { useQuery } from "@tanstack/react-query";
import { Monitor, Smartphone } from "lucide-react";
import { useRouter } from "next/navigation";
import { Dialog } from "radix-ui";
import { useContext, useEffect, useRef, useState } from "react";
import { leaveFirstPage } from "@/components/shared/page-title";
import { Button } from "@/components/ui/button";
import { useMediaQuery } from "@/lib/use-media-query";
import { SitePlace, useSitePathname } from "../components/site-place";
import { keyOf, templatesQuery } from "../templates/api";
import { target, UseTemplate } from "../templates/use-template";
import { previewBase } from "../templates/words";
import { readPreviewAddress } from "./address";
import { PhoneFrame } from "./phone-frame";

const devices = [
  { isPhone: true, label: "Celular", Icon: Smartphone },
  { isPhone: false, label: "Computador", Icon: Monitor },
];

// Over the whole screen, and not a page without the menu: the notices and what was read stay the same on both sides.
// `onClose` is of one that has no address: it goes on in a `SitePlace`, and closing it shows what is behind.
export function PreviewShell({ onClose, children }: { onClose?: () => void; children: React.ReactNode }) {
  const router = useRouter();
  const place = useContext(SitePlace);
  const go = place?.go ?? router.push;
  const { choice, path } = readPreviewAddress(useSitePathname());
  const isWide = useMediaQuery("(min-width: 1024px)");
  const [asksPhone, setAsksPhone] = useState(false);
  const isPhone = isWide && asksPhone;
  const bar = useRef<HTMLDivElement>(null);
  const pages = useRef<HTMLDivElement>(null);
  const { data: templates } = useQuery(templatesQuery);
  const all = templates && [...templates.ready, ...templates.own];
  const name = choice && all?.find(({ look }) => keyOf(look.from) === keyOf(choice))?.name;
  const leave = () => {
    // It may be the first page of its tab.
    leaveFirstPage();
    router.push(choice ? "/meu-site/modelos" : "/meu-site");
  };
  const close = onClose ?? leave;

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
    if (!href.startsWith("#")) return go(href);
    // Only in the site: the page behind it has the same "conteudo".
    const place = event.currentTarget.querySelector<HTMLElement>(href);
    place?.focus();
    place?.scrollIntoView();
  };
  // Before the links of the router, which would take the person out of a preview without an address.
  const keep = (event: React.MouseEvent) => {
    if (!place || event.button || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    const href = (event.target as Element).closest("a")?.getAttribute("href");
    if (!href?.startsWith(previewBase)) return;
    event.preventDefault();
    go(href);
  };
  const search = (event: React.FormEvent) => {
    const form = event.target as HTMLFormElement;
    const action = form.getAttribute("action");
    if (event.defaultPrevented || !action) return;
    event.preventDefault();
    const asked = [...new FormData(form)].filter((field): field is [string, string] => typeof field[1] === "string");
    go(`${action}?${new URLSearchParams(asked)}`);
  };

  const site = (
    <div
      className="contents"
      onClickCapture={keep}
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
                {choice ? `Prévia${name ? `: ${name}` : ""}. Só você vê.` : "Prévia. Só você vê esta página."}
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
            {choice && <UseTemplate key={keyOf(choice)} choice={choice} headingRef={bar} onDone={close} />}
            <Button variant="outline" className={target} onClick={close}>
              {choice || onClose ? "Fechar" : "Voltar para Meu site"}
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
