import { act, renderHook, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { PossibleMatches, usePossibleMatches, type PossibleMatch } from "./possible-matches";
import { renderSignedIn } from "./test-support";

const match: PossibleMatch = {
  id: "bia",
  name: "Bia Inventada",
  whatsapp: "+351912345678",
  email: "bia@exemplo.com",
  reasons: ["whatsapp", "name"],
};

describe("possible matches", () => {
  it("takes the focus and says why each person matches", async () => {
    const onUse = vi.fn();
    const onCreateAnyway = vi.fn();
    renderSignedIn(<PossibleMatches matches={[match]} pending={false} onUse={onUse} onCreateAnyway={onCreateAnyway} />);
    expect(screen.getByRole("heading", { name: "Esta pessoa já está cadastrada?" })).toHaveFocus();
    expect(screen.getByText("Mesmo WhatsApp · Nome parecido")).toBeInTheDocument();
    expect(screen.getByText("+351 912 345 678")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Usar este cadastro: Bia Inventada" }));
    expect(onUse).toHaveBeenCalledWith(match);
    await userEvent.click(screen.getByRole("button", { name: "É outra pessoa: cadastrar mesmo assim" }));
    expect(onCreateAnyway).toHaveBeenCalledOnce();
  });

  it("lets a new person through and holds a likely one, up to 5", async () => {
    const find = vi.fn(async (name: string) => (name === "Bia" ? Array<PossibleMatch>(6).fill(match) : []));
    const { result } = renderHook(() => usePossibleMatches(find));
    await act(async () => expect(await result.current.isNew("Caio")).toBe(true));
    await act(async () => expect(await result.current.isNew("Bia")).toBe(false));
    expect(result.current.matches).toHaveLength(5);
    act(() => result.current.clear());
    expect(result.current.matches).toHaveLength(0);
  });

  it("drops an answer about a person who was changed meanwhile, and passes a failure on", async () => {
    let answer: (found: PossibleMatch[]) => void = () => {};
    const { result } = renderHook(() =>
      usePossibleMatches(() => new Promise<PossibleMatch[]>((resolve) => (answer = resolve))),
    );
    await act(async () => {
      const check = result.current.isNew("Bia");
      result.current.clear();
      answer([]);
      expect(await check).toBe(false);
    });
    const failing = renderHook(() => usePossibleMatches(() => Promise.reject(new Error("rede"))));
    await expect(failing.result.current.isNew("Bia")).rejects.toThrow("rede");
  });
});
