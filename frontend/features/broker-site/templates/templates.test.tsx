import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { inDoubt } from "@/components/shared/in-doubt";
import { Toaster } from "@/components/ui/sonner";
import { templates } from "@/e2e/site-templates-looks";
import { server } from "@/test/server";
import { readPreviewAddress } from "../preview/address";
import { PreviewShell } from "../preview/preview-shell";
import { doubt, type MySite } from "./api";
import { TemplateRow } from "./template-row";
import { TemplatesPage } from "./templates-page";
import { noticeTexts } from "./words";

const place = vi.hoisted(() => ({ pathname: "", push: vi.fn() }));
vi.mock("next/navigation", () => ({ usePathname: () => place.pathname, useRouter: () => ({ push: place.push }) }));
vi.mock("@/lib/api/send", async (original) => ({ ...(await original<object>()), confirmPerson: vi.fn() }));

const siteUrl = "*/api/site";
const lookUrl = "*/api/site/look";
const undoUrl = "*/api/site/look/undo";

const mine: MySite = {
  version: 4,
  state: "off",
  missing: [],
  address: "ana-exemplo",
  address_changes_left: 5,
  accent: "green",
  headline: null,
  whatsapp: null,
  look: templates[0].look,
  look_name: "Vitrine",
  is_look_unreadable: false,
  has_previous_look: false,
  look_notices: [],
  has_active_form: true,
  listings: { chosen: 0, shown: 0, shown_for_sale: 0, shown_for_rent: 0, with_hold: 0, waiting_check: 0 },
  is_indexed: false,
  off_reason: null,
  next_address_change_on: null,
  portrait: null,
};
const changed: MySite = { ...mine, version: 5, look: templates[1].look, look_name: "Apresentação", has_previous_look: true };

const answer = (site: MySite) => HttpResponse.json({ data: site });
const refuse = (status: number, code: string) => HttpResponse.json({ error: { code, message: "x" } }, { status });

function serve(site: MySite) {
  server.use(
    http.get(siteUrl, () => answer(site)),
    http.get("*/api/site/templates", () => HttpResponse.json({ data: { ready: templates } })),
  );
}

function open(page: React.ReactNode, pathname = "/meu-site/previa/apresentacao") {
  place.pathname = pathname;
  return render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      {page}
      <Toaster />
    </QueryClientProvider>,
  );
}

const unreadable = /Não deu para ler o modelo salvo no seu site, e por isso ele aparece com o modelo Vitrine\./;
const use = () => screen.findByRole("button", { name: "Usar no meu site" });

beforeEach(() => {
  place.push.mockReset();
  serve(mine);
});

describe("the address of the preview", () => {
  it.each([
    ["/meu-site/previa", undefined, "/meu-site/previa", ""],
    ["/meu-site/previa/imoveis/casa-im-0042", undefined, "/meu-site/previa", "/imoveis/casa-im-0042"],
    ["/meu-site/previa/busca-primeiro", "direct", "/meu-site/previa/busca-primeiro", ""],
    ["/meu-site/previa/bairros/contato", "districts", "/meu-site/previa/bairros", "/contato"],
    ["/meu-site/previa/outro", undefined, "/meu-site/previa", "/outro"],
  ])("reads %s", (pathname, ready, base, path) => {
    expect(readPreviewAddress(pathname)).toEqual({ ready, base, path });
  });
});

describe("the choice", () => {
  it("says which one the site has, and links each one to its preview", async () => {
    open(<TemplatesPage />);
    const links = await screen.findAllByRole("link");
    expect(links.map((link) => link.getAttribute("href"))).toEqual(
      ["vitrine", "apresentacao", "busca-primeiro", "bairros"].map((word) => `/meu-site/previa/${word}`),
    );
    expect(links.filter((link) => link.hasAttribute("aria-current"))).toEqual([links[0]]);
    expect(links[0]).toHaveTextContent("No seu site");
  });

  it("says that the saved one could not be read, before another one is chosen", async () => {
    const { unmount } = open(<TemplatesPage />);
    expect(await screen.findAllByRole("link")).toHaveLength(4);
    expect(screen.queryByText(unreadable)).not.toBeInTheDocument();
    unmount();

    serve({ ...mine, is_look_unreadable: true });
    open(<TemplatesPage />);
    expect(await screen.findByText(unreadable)).toBeInTheDocument();
  });

  it("reads again what failed", async () => {
    server.use(http.get("*/api/site/templates", () => refuse(500, "internal")));
    open(<TemplatesPage />);
    expect(await screen.findByText("Não foi possível carregar os modelos.")).toBeInTheDocument();
    serve(mine);
    await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
    expect(await screen.findAllByRole("link")).toHaveLength(4);
  });
});

describe("the links inside the preview", () => {
  it("leaves an e-mail to the browser", async () => {
    let wasTaken: boolean | undefined;
    window.addEventListener(
      "click",
      (event) => {
        wasTaken = event.defaultPrevented;
        event.preventDefault();
      },
      { once: true },
    );
    open(<PreviewShell><a href="mailto:suporte@exemplo.com">Avisar</a></PreviewShell>);
    await userEvent.click(screen.getByRole("link", { name: "Avisar" }));
    expect(wasTaken).toBe(false);
    expect(place.push).not.toHaveBeenCalled();
  });

  it("opens a page of the site by the router", async () => {
    // A plain link on purpose: the preview has to take the click from links that are not a Link.
    // eslint-disable-next-line @next/next/no-html-link-for-pages
    open(<PreviewShell><a href="/meu-site/previa/bairros/imoveis">Ver a primeira página</a></PreviewShell>);
    await userEvent.click(screen.getByRole("link", { name: "Ver a primeira página" }));
    expect(place.push).toHaveBeenCalledExactlyOnceWith("/meu-site/previa/bairros/imoveis");
  });

  it("goes to the content of the site, and not to the one of the page behind it", async () => {
    Element.prototype.scrollIntoView = vi.fn();
    open(
      <>
        <main id="conteudo" tabIndex={-1}>Atrás</main>
        <PreviewShell>
          <a href="#conteudo">Pular para o conteúdo</a>
          <main id="conteudo" tabIndex={-1}>Site</main>
        </PreviewShell>
      </>,
    );
    await userEvent.click(screen.getByRole("link", { name: "Pular para o conteúdo" }));
    expect(screen.getByText("Site")).toHaveFocus();
    expect(place.push).not.toHaveBeenCalled();
  });
});

describe("using a template", () => {
  it("off the air changes at once, with the version that was read", async () => {
    const sent: unknown[] = [];
    server.use(
      http.put(lookUrl, async ({ request }) => {
        sent.push(await request.json());
        serve(changed);
        return answer(changed);
      }),
    );
    open(<PreviewShell>pages</PreviewShell>);
    await userEvent.click(await use());
    expect(await screen.findByText("Modelo trocado.")).toBeInTheDocument();
    expect(sent).toEqual([{ version: 4, ready: "portrait" }]);
    await waitFor(() => expect(place.push).toHaveBeenCalledWith("/meu-site/modelos"));
  });

  it("on the air sends nothing before the answer to the question", async () => {
    const save = vi.fn(() => answer({ ...changed, state: "on" }));
    serve({ ...mine, state: "on" });
    server.use(http.put(lookUrl, save));
    open(<PreviewShell>pages</PreviewShell>);
    await userEvent.click(await use());
    const question = await screen.findByRole("alertdialog", { name: "Usar este modelo agora?" });
    expect(save).not.toHaveBeenCalled();
    await userEvent.click(within(question).getByRole("button", { name: "Usar agora" }));
    await waitFor(() => expect(save).toHaveBeenCalledOnce());
  });

  it("a second press while it saves sends nothing more", async () => {
    let finish = () => {};
    const save = vi.fn(async () => {
      await new Promise<void>((resolve) => (finish = resolve));
      return answer(changed);
    });
    server.use(http.put(lookUrl, save));
    open(<PreviewShell>pages</PreviewShell>);
    await userEvent.click(await use());
    await userEvent.click(await screen.findByRole("button", { name: "Trocando…" }));
    await waitFor(() => expect(save).toHaveBeenCalled());
    finish();
    await waitFor(() => expect(place.push).toHaveBeenCalled());
    expect(save).toHaveBeenCalledOnce();
  });

  it("changed in another tab: stays in the preview, reads again and sends the new version", async () => {
    const sent: unknown[] = [];
    server.use(
      http.put(lookUrl, async ({ request }) => {
        const body = (await request.json()) as { version: number };
        sent.push(body.version);
        return body.version === 9 ? answer({ ...changed, version: 10 }) : refuse(409, "conflict");
      }),
    );
    open(<PreviewShell>pages</PreviewShell>);
    const button = await use();
    serve({ ...mine, version: 9 });
    await userEvent.click(button);
    expect(await screen.findByText(/O modelo que você está vendo continua escolhido\./)).toBeInTheDocument();
    expect(place.push).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Recarregar" }));
    await waitFor(() => expect(screen.queryByText(/continua escolhido/)).not.toBeInTheDocument());
    expect(screen.getByRole("group", { name: "Prévia: Apresentação. Só você vê." })).toHaveFocus();
    await userEvent.click(await use());
    await waitFor(() => expect(sent).toEqual([4, 9]));
  });

  it("without an answer it does not say that nothing changed", async () => {
    server.use(http.put(lookUrl, () => HttpResponse.error()));
    open(<PreviewShell>pages</PreviewShell>);
    await userEvent.click(await use());
    expect(await screen.findByText(/Não deu para confirmar se o modelo foi trocado\. Confira antes de repetir\./)).toBeInTheDocument();
    expect(place.push).not.toHaveBeenCalled();
  });

  it("after a lost answer, a refusal does not say that somebody else changed it", async () => {
    const replies = [() => HttpResponse.error(), () => refuse(409, "conflict")];
    server.use(http.put(lookUrl, () => replies.shift()!()));
    open(<PreviewShell>pages</PreviewShell>);
    await userEvent.click(await use());
    expect(await screen.findByText(/Não deu para confirmar/)).toBeInTheDocument();
    await userEvent.click(await use());
    expect(await screen.findByRole("button", { name: "Recarregar" })).toBeInTheDocument();
    expect(screen.getByText(/Não deu para confirmar/)).toBeInTheDocument();
    expect(screen.queryByText(/alterados em outro lugar/)).not.toBeInTheDocument();
  });

  it.each([
    ["", false, /não foi salva/i],
    [", also when an earlier one was lost", true, /Não deu para confirmar/],
  ])("an answer that arrives after the preview closed is still said, and opens nothing%s", async (_name, wasLost, text) => {
    if (wasLost) inDoubt.add(doubt);
    let finish = () => {};
    server.use(
      http.put(lookUrl, async () => {
        await new Promise<void>((resolve) => (finish = resolve));
        return refuse(409, "conflict");
      }),
    );
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    place.pathname = "/meu-site/previa/apresentacao";
    const screenOf = (isOpen: boolean) => (
      <QueryClientProvider client={client}>
        {isOpen && <PreviewShell>pages</PreviewShell>}
        <Toaster />
      </QueryClientProvider>
    );
    const { rerender } = render(screenOf(true));
    await userEvent.click(await use());
    await screen.findByRole("button", { name: "Trocando…" });
    rerender(screenOf(false));
    await waitFor(() => finish());
    finish();
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(place.push).not.toHaveBeenCalled();
  });
});

describe("the row “Modelo”", () => {
  const openRow = async (site: MySite) => {
    open(<TemplateRow site={site} />);
    await userEvent.click(screen.getByRole("button", { name: /Modelo/ }));
  };

  it("says each thing that does not appear, and offers no return without a previous one", async () => {
    const kinds = Object.keys(noticeTexts) as (keyof typeof noticeTexts)[];
    await openRow({ ...mine, look_notices: kinds.map((kind) => ({ kind })) });
    for (const kind of kinds) expect(screen.getByText(noticeTexts[kind].text, { exact: false })).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Ver perfil" })).toHaveLength(2);
    expect(screen.queryByRole("button", { name: "Voltar ao anterior" })).not.toBeInTheDocument();
  });

  it.each([
    ["changed in another tab", () => refuse(409, "conflict"), /não foi salva/i],
    ["without an answer", () => HttpResponse.error(), /Não deu para confirmar se o modelo foi trocado/],
  ])("says when going back failed: %s", async (_name, reply, text) => {
    server.use(http.post(undoUrl, reply));
    await openRow(changed);
    await userEvent.click(screen.getByRole("button", { name: "Voltar ao anterior" }));
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.queryByText("Modelo trocado.")).not.toBeInTheDocument();
  });

  it("says that the saved one could not be read, before going back writes over it", async () => {
    await openRow({ ...mine, is_look_unreadable: true, has_previous_look: true });
    expect(screen.getByText(unreadable)).toBeInTheDocument();
  });

  it("a refusal after a lost answer does not say that nothing was saved", async () => {
    inDoubt.add(doubt);
    server.use(http.post(undoUrl, () => refuse(409, "conflict")));
    await openRow(changed);
    await userEvent.click(screen.getByRole("button", { name: "Voltar ao anterior" }));
    expect(await screen.findByText(/Não deu para confirmar se o modelo foi trocado/)).toBeInTheDocument();
  });

  it("two presses go back only once, also from two places", async () => {
    let finish = () => {};
    const undo = vi.fn(async () => {
      await new Promise<void>((resolve) => (finish = resolve));
      return answer({ ...mine, version: 6, has_previous_look: true });
    });
    server.use(http.post(undoUrl, undo));
    // The second row is the place of the notice, which also has the button.
    open(<><TemplateRow site={changed} /><TemplateRow site={changed} /></>);
    for (const row of screen.getAllByRole("button", { name: /Modelo/ })) await userEvent.click(row);
    const [first, second] = screen.getAllByRole("button", { name: "Voltar ao anterior" });
    await userEvent.dblClick(first);
    await userEvent.click(second);
    await waitFor(() => expect(undo).toHaveBeenCalled());
    finish();
    expect(await screen.findByText("Modelo trocado.")).toBeInTheDocument();
    expect(undo).toHaveBeenCalledOnce();
  });
});
