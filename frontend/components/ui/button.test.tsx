import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { Button } from "./button";

it("sends the form only when the button says so", async () => {
  const send = vi.fn((event: React.FormEvent) => event.preventDefault());
  render(
    <form onSubmit={send}>
      <Button>Abrir</Button>
      <Button type="submit">Exportar</Button>
      <Button asChild>
        <a href="#ajuda">Ajuda</a>
      </Button>
    </form>,
  );
  await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
  expect(send).not.toHaveBeenCalled();
  await userEvent.click(screen.getByRole("button", { name: "Exportar" }));
  expect(send).toHaveBeenCalledOnce();
  expect(screen.getByRole("link", { name: "Ajuda" })).not.toHaveAttribute("type");
  expect(screen.getByRole("button", { name: "Exportar" })).toHaveAttribute("formmethod", "post");
  expect(screen.getByRole("button", { name: "Abrir" })).not.toHaveAttribute("formmethod");
  expect(screen.getByRole("link", { name: "Ajuda" })).not.toHaveAttribute("formmethod");
});
