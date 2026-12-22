import { useState } from "react";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { CodeField } from "./code-field";
import { FormField } from "./form-field";
import { PasswordField } from "./password-field";
import { formatPhone, PhoneField } from "./phone-field";
import { SubmitButton } from "./submit-button";

function PasswordForm({ showRules = true }: { showRules?: boolean }) {
  const [value, setValue] = useState("");
  return (
    <form onSubmit={(event) => event.preventDefault()}>
      <FormField label="Senha" error="Erro da senha">
        {(control) => (
          <PasswordField {...control} showRules={showRules} value={value} onChange={(e) => setValue(e.target.value)} />
        )}
      </FormField>
      <SubmitButton pending={false} pendingLabel="Enviando…">
        Continuar
      </SubmitButton>
    </form>
  );
}

function PhoneForm({ initial = "" }: { initial?: string }) {
  const [value, setValue] = useState(initial);
  return <PhoneField aria-label="Celular com DDD" value={value} onChange={(e) => setValue(e.target.value)} />;
}

describe("FormField", () => {
  it("links the label, the error and the help to the control", () => {
    render(
      <FormField label="Nome" help="Como no documento." error="Informe seu nome.">
        {(control) => <input {...control} />}
      </FormField>,
    );
    const input = screen.getByLabelText("Nome");
    expect(input).toBeInvalid();
    expect(input).toHaveAccessibleDescription("Informe seu nome. Como no documento.");
  });
});

describe("PasswordField", () => {
  it("shows, hides and goes back to hidden on submit", async () => {
    render(<PasswordForm />);
    const input = screen.getByLabelText("Senha");
    expect(input).toHaveAttribute("type", "password");
    await userEvent.click(screen.getByRole("button", { name: "Mostrar senha" }));
    expect(input).toHaveAttribute("type", "text");
    expect(screen.getByRole("button", { name: "Ocultar senha" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(input).toHaveAttribute("type", "password");
  });

  it("updates the live rules and announces only when both are met", async () => {
    render(<PasswordForm />);
    const input = screen.getByLabelText("Senha");
    const [length, special] = within(screen.getByRole("list")).getAllByRole("listitem");
    expect(input).toHaveAccessibleDescription(/Erro da senha.*Pelo menos 10 caracteres/);
    expect(length).toHaveTextContent("pendente");
    await userEvent.type(input, "senhalonga1");
    expect(length).toHaveTextContent("cumprida");
    expect(special).toHaveTextContent("pendente");
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
    await userEvent.type(input, "!");
    expect(special).toHaveTextContent("cumprida");
    expect(screen.getByRole("status")).toHaveTextContent("A senha atende às regras.");
  });

  it("has no rules for a current password", () => {
    render(<PasswordForm showRules={false} />);
    expect(screen.queryByRole("list")).not.toBeInTheDocument();
  });
});

describe("PhoneField", () => {
  it.each([
    ["11912345678", "(11) 91234-5678"],
    ["+55 (11) 91234-5678", "(11) 91234-5678"],
    ["5511912345678", "(11) 91234-5678"],
    ["011 91234 5678", "(11) 91234-5678"],
    ["\u00a0+55\u00a011\u00a091234-5678\u00a0", "(11) 91234-5678"],
    ["55999998888", "(55) 99999-8888"],
    ["559999988881", "(55) 99999-8888"],
    ["+551134567890", "(11) 3456-7890"],
    ["113456789012", "(11) 3456-7890"],
    ["11", "(11"],
    ["", ""],
  ])("formats %s as %s", (raw, formatted) => {
    expect(formatPhone(raw)).toBe(formatted);
  });

  it("formats while typing and lets everything be erased", async () => {
    render(<PhoneForm />);
    const input = screen.getByLabelText("Celular com DDD");
    await userEvent.type(input, "11912345678");
    expect(input).toHaveValue("(11) 91234-5678");
    await userEvent.type(input, "{Backspace>11/}");
    expect(input).toHaveValue("");
    await userEvent.click(input);
    await userEvent.paste("+55 11 91234-5678");
    expect(input).toHaveValue("(11) 91234-5678");
  });

  it("keeps the caret in place when a middle digit changes", async () => {
    render(<PhoneForm initial="(11) 91234-5678" />);
    const input = screen.getByLabelText<HTMLInputElement>("Celular com DDD");
    await userEvent.type(input, "{Backspace}0", { initialSelectionStart: 7, initialSelectionEnd: 7 });
    expect(input).toHaveValue("(11) 90234-5678");
    expect(input.selectionStart).toBe(7);
  });
});

describe("CodeField", () => {
  it("accepts a pasted code with a space, keeps 6 digits and never submits by itself", async () => {
    const onSubmit = vi.fn((event: React.FormEvent) => event.preventDefault());
    render(
      <form onSubmit={onSubmit}>
        <CodeField aria-label="Código" autoComplete="one-time-code" />
      </form>,
    );
    const input = screen.getByLabelText("Código");
    await userEvent.click(input);
    await userEvent.paste("123 456");
    expect(input).toHaveValue("123456");
    await userEvent.type(input, "7a");
    expect(input).toHaveValue("123456");
    expect(onSubmit).not.toHaveBeenCalled();
  });
});

describe("SubmitButton", () => {
  it("ignores clicks and Enter while pending and stays focusable", async () => {
    const onSubmit = vi.fn((event: React.FormEvent) => event.preventDefault());
    render(
      <form onSubmit={onSubmit}>
        <input aria-label="Nome" />
        <SubmitButton pending pendingLabel="Entrando…">
          Entrar
        </SubmitButton>
      </form>,
    );
    const button = screen.getByRole("button", { name: "Entrando…" });
    expect(button).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(button);
    await userEvent.type(screen.getByLabelText("Nome"), "Ana{Enter}");
    expect(onSubmit).not.toHaveBeenCalled();
    expect(button).toBeEnabled();
  });
});
