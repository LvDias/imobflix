import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ContactSearch, type SearchContacts } from "./contact-search";
import { toContactQuery } from "./private-search";
import { bia, renderSignedIn } from "./test-support";

const field = () => screen.getByRole("searchbox", { name: "Buscar cliente" });

describe("ContactSearch", () => {
  it("searches once after the typing stops, from 2 characters on", async () => {
    const search = vi.fn<SearchContacts>(async () => [bia]);
    const onPick = vi.fn();
    renderSignedIn(<ContactSearch search={search} onPick={onPick} />);
    await userEvent.type(field(), "b");
    await new Promise((resolve) => setTimeout(resolve, 400));
    expect(search).not.toHaveBeenCalled();
    await userEvent.type(field(), "ia");
    expect(await screen.findByText("1 cliente encontrado.")).toBeInTheDocument();
    expect(search).toHaveBeenCalledOnce();
    expect(search.mock.calls[0][0]).toEqual({ text: "bia" });
    const row = screen.getByRole("button", { name: /Bia Inventada/ });
    expect(row).toHaveTextContent("(62) 99999-0000 · Comprador");
    await userEvent.click(row);
    expect(onPick).toHaveBeenCalledWith(bia);
  });

  it.each([
    ["Maria Souza", { name: "Maria Souza", whatsapp: "" }],
    ["(62) 90000-0000", { name: "", whatsapp: "+5562900000000" }],
    ["+351 912 345 678", { name: "", whatsapp: "+351912345678" }],
    ["529.982.247-25", { name: "", whatsapp: "" }],
    ["52998224725", { name: "", whatsapp: "" }],
    ["Bia 529.982.247-25", { name: "", whatsapp: "" }],
    ["bia@exemplo.com", { name: "", whatsapp: "" }],
    ["", { name: "", whatsapp: "" }],
  ])("always offers a new customer, and hands over what was typed: %s", async (typed, person) => {
    const onCreate = vi.fn();
    renderSignedIn(
      <ContactSearch
        search={async () => {
          throw new Error("rede");
        }}
        onPick={() => {}}
        onCreate={onCreate}
      />,
    );
    if (typed) await userEvent.type(field(), typed);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar novo cliente" }));
    expect(onCreate).toHaveBeenCalledExactlyOnceWith(person);
  });

  it("shows at most 5 and offers a new customer below them", async () => {
    const people = Array.from({ length: 7 }, (_, index) => ({ ...bia, id: String(index), name: `Pessoa ${index}` }));
    const onCreate = vi.fn();
    renderSignedIn(<ContactSearch search={async () => people} onPick={() => {}} onCreate={onCreate} />);
    await userEvent.type(field(), "pessoa");
    const list = await screen.findByRole("list", { name: "Clientes encontrados" });
    expect(within(list).getAllByRole("button")).toHaveLength(5);
    const create = screen.getByRole("button", { name: "Cadastrar novo cliente" });
    expect(list.compareDocumentPosition(create)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  });

  it("does not let someone already in the deal be picked", async () => {
    renderSignedIn(<ContactSearch search={async () => [bia]} onPick={() => {}} participantIds={["bia"]} />);
    await userEvent.type(field(), "bia");
    expect(await screen.findByText(/Já participa/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Bia/ })).not.toBeInTheDocument();
  });

  it("says when nobody is found, and tries again after a failure", async () => {
    const search = vi.fn<SearchContacts>().mockRejectedValueOnce(new Error("rede")).mockResolvedValue([]);
    renderSignedIn(<ContactSearch search={search} onPick={() => {}} />);
    await userEvent.type(field(), "zé");
    await userEvent.click(await screen.findByRole("button", { name: "Tentar novamente" }));
    expect(await screen.findByText("Nenhum cliente encontrado.")).toBeInTheDocument();
    expect(screen.queryByRole("list")).not.toBeInTheDocument();
    expect(field()).toHaveFocus();
  });

  it("never sends the form around it on Enter", async () => {
    const onSubmit = vi.fn();
    renderSignedIn(
      <form onSubmit={onSubmit}>
        <ContactSearch search={async () => []} onPick={() => {}} />
      </form>,
    );
    await userEvent.type(field(), "bia{Enter}");
    await waitFor(() => expect(screen.getByText("Nenhum cliente encontrado.")).toBeInTheDocument());
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("keeps a whole CPF or CNPJ apart from the text", () => {
    expect(toContactQuery("529.982.247-25")).toEqual({ document: "529.982.247-25" });
    expect(toContactQuery("11.222.333/0001-81")).toEqual({ document: "11.222.333/0001-81" });
    expect(toContactQuery("(62) 99999-0000")).toEqual({ text: "(62) 99999-0000" });
  });

  it("asks for both when a mobile number is also a valid CPF", () => {
    expect(toContactQuery("62999989970")).toEqual({ documentOrWhatsapp: "62999989970" });
    expect(toContactQuery("629.999.899-70")).toEqual({ document: "629.999.899-70" });
  });

  it.each(["529.982.247-2", "529.982.247-26", "Bia 529.982.247-25", "12ABC34501DE3"])(
    "asks nothing about %s, with or without access to documents",
    async (text) => {
      const search = vi.fn<SearchContacts>(async () => [bia]);
      const { unmount } = renderSignedIn(<ContactSearch search={search} onPick={() => {}} />);
      await userEvent.click(field());
      await userEvent.paste(text);
      expect(await screen.findByText(/Digite o CPF ou CNPJ completo, sem outras palavras/)).toBeInTheDocument();
      unmount();
      renderSignedIn(<ContactSearch search={search} onPick={() => {}} />, ["customer:read"]);
      await userEvent.click(field());
      await userEvent.paste(text);
      expect(await screen.findByText(/Você não pode buscar por CPF ou CNPJ/)).toBeInTheDocument();
      await new Promise((resolve) => setTimeout(resolve, 400));
      expect(search).not.toHaveBeenCalled();
    },
  );

  it("does not search by document without access to documents", async () => {
    const search = vi.fn<SearchContacts>(async () => [bia]);
    renderSignedIn(<ContactSearch search={search} onPick={() => {}} />, ["customer:read"]);
    await userEvent.click(field());
    await userEvent.paste("529.982.247-25");
    expect(
      await screen.findByText("Você não pode buscar por CPF ou CNPJ. Use nome, WhatsApp ou e-mail."),
    ).toBeInTheDocument();
    await new Promise((resolve) => setTimeout(resolve, 400));
    expect(search).not.toHaveBeenCalled();
    await userEvent.clear(field());
    await userEvent.paste("62999989970");
    expect(await screen.findByText("1 cliente encontrado.")).toBeInTheDocument();
    expect(search.mock.calls[0][0]).toEqual({ documentOrWhatsapp: "62999989970" });
  });
});
