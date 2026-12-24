import { act, fireEvent, screen } from "@testing-library/react";
import { Activity, useState } from "react";

// Next hides the page left behind and shows it again on the way back.
export function PageLeftBehind({ children }: { children: React.ReactNode }) {
  const [hidden, setHidden] = useState(false);
  return (
    <>
      <button aria-hidden onClick={() => setHidden(true)}>Sair da página</button>
      <button aria-hidden onClick={() => setHidden(false)}>Voltar à página</button>
      <Activity mode={hidden ? "hidden" : "visible"}>{children}</Activity>
    </>
  );
}

export async function hidePage(hidden: boolean) {
  fireEvent.click(screen.getByText(hidden ? "Sair da página" : "Voltar à página"));
  // The sheet moves the focus a little after it leaves the screen.
  await act(() => new Promise((resolve) => setTimeout(resolve, 20)));
}
