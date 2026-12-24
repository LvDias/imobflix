import { useRef } from "react";
import { QueryClientProvider, useQuery } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { ApiError } from "@/lib/api/client";
import { HomeBlock } from "./home-block";
import { createQueryClient } from "./providers";

function Block({ title, load }: { title: string; load: () => Promise<string[]> }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useQuery({ queryKey: [title], queryFn: load });
  return (
    <HomeBlock
      title={title}
      count={query.data?.length}
      empty="Nada para hoje."
      query={query}
      headingRef={headingRef}
      action={<a href="/agenda">Ver agenda</a>}
    >
      <ul>
        {query.data?.map((item) => (
          <li key={item}>{item}</li>
        ))}
      </ul>
    </HomeBlock>
  );
}

const show = (blocks: React.ReactNode) =>
  render(<QueryClientProvider client={createQueryClient()}>{blocks}</QueryClientProvider>);

describe("HomeBlock", () => {
  it("shows its number, items and link", async () => {
    show(<Block title="Para hoje" load={async () => ["Ligar", "Visitar"]} />);
    expect(await screen.findByRole("region", { name: "Para hoje (2)" })).toHaveTextContent("LigarVisitar");
    expect(screen.getByRole("link", { name: "Ver agenda" })).toBeInTheDocument();
  });

  it("says when there is nothing", async () => {
    show(<Block title="Para hoje" load={async () => []} />);
    expect(await screen.findByText("Nada para hoje.")).toBeInTheDocument();
  });

  it("shows that it is loading", async () => {
    show(<Block title="Para hoje" load={() => new Promise(() => {})} />);
    expect(await screen.findByText("Carregando…")).toBeInTheDocument();
  });

  it("fails alone and tries again without losing the focus", async () => {
    let fails = true;
    let answer = () => {};
    const answered = new Promise<void>((resolve) => {
      answer = resolve;
    });
    show(
      <>
        <Block
          title="Para hoje"
          load={async () => {
            if (fails) throw new ApiError(new Response(null, { status: 404 }), undefined);
            await answered;
            return ["Ligar"];
          }}
        />
        <Block title="Aniversários" load={async () => ["Bia"]} />
      </>,
    );
    expect(await screen.findByRole("alert")).toHaveTextContent("Não foi possível carregar.");
    expect(await screen.findByText("Bia")).toBeInTheDocument();
    fails = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
    expect(screen.queryByRole("button", { name: "Tentar novamente" })).not.toBeInTheDocument();
    expect(await screen.findByText("Carregando…")).toBeInTheDocument();
    answer();
    expect(await screen.findByText("Ligar")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Para hoje (1)" })).toHaveFocus();
  });
});
