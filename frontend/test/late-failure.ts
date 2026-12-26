import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { toast } from "sonner";
import { expect, vi } from "vitest";

export function heldRequest() {
  let release = () => {};
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  const fail = async () => {
    await held;
    return HttpResponse.json({ error: { code: "internal", message: "x", field: null } }, { status: 500 });
  };
  return { held, release: () => release(), fail };
}

export async function expectFailureAfterDiscarding(
  sheet: HTMLElement,
  {
    send = "Salvar",
    asks = true,
    title,
    release,
    // False for a failure that says by itself that nothing was done.
    unconfirmed = `O envio de “${title}” pode ter sido salvo. Confira antes de repetir.`,
  }: { send?: string; asks?: boolean; title: string; release: () => void; unconfirmed?: string | false },
) {
  const notice = vi.spyOn(toast, "error");
  await userEvent.click(within(sheet).getByRole("button", { name: send }));
  await userEvent.keyboard("{Escape}");
  if (asks) await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
  await waitFor(() => expect(sheet).not.toBeInTheDocument());
  expect(notice).not.toHaveBeenCalled();
  release();
  await waitFor(() =>
    unconfirmed
      ? expect(notice).toHaveBeenCalledExactlyOnceWith(unconfirmed, expect.objectContaining({ duration: Infinity }))
      : expect(notice).toHaveBeenCalledExactlyOnceWith(expect.stringMatching(/^Não foi possível concluir\. /), {
          description: `O envio de “${title}” falhou depois que você fechou.`,
        }),
  );
  notice.mockRestore();
}
