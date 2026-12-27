"use client";

import { useId, useRef, useState } from "react";
import { shownTitle } from "@/components/shared/shown-element";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { choose, useReminderChoice } from "./reminder-choice";
import { playReminder } from "./reminder-sound";

const played = "O som tocou agora. Se você não ouviu, confira o volume do aparelho e se esta aba está sem som.";
const refused =
  "O navegador não deixou tocar o som. Os avisos aparecem na tela mesmo assim. Libere o som deste site nas configurações do navegador e teste de novo.";
const notKept = "Este navegador não guardou a sua escolha.";

// `onlyUntilChosen`: in the agenda it only asks. Who answered finds it in Configurações.
export function SoundReminders({ onlyUntilChosen = false }: { onlyUntilChosen?: boolean }) {
  const id = useId();
  const mainRef = useRef<HTMLButtonElement>(null);
  const choice = useReminderChoice();
  const [isInUse, setIsInUse] = useState(false);
  const [result, setResult] = useState("");
  if (onlyUntilChosen && choice && !isInUse) return null;
  const isOn = choice === "on";

  async function sound() {
    setIsInUse(true);
    // Before anything else: the browser only accepts it as a part of the press.
    const playing = playReminder();
    const isKept = isOn || choose("on");
    setResult(isKept ? ((await playing) ? played : refused) : notKept);
  }

  function turnOff() {
    if (!choose("off")) return setResult(notKept);
    setResult("");
    if (isOn) return mainRef.current?.focus();
    setIsInUse(false);
    shownTitle()?.focus();
  }

  return (
    <section aria-labelledby={id}>
      <Card className="gap-3 p-4">
        <h2 id={id} className="text-base font-semibold">
          Avisos com som
        </h2>
        <p className="text-sm text-muted-foreground">
          {isOn
            ? "Ligados neste aparelho. Deixe o Imobflix aberto. Depois de abrir ou recarregar a página, toque nela uma vez: sem isso, o navegador mostra o aviso sem o som."
            : "Com o Imobflix aberto, um aviso com som aparece 10 minutos antes e na hora de cada follow-up seu que tem horário."}
        </p>
        <div className="flex flex-wrap gap-2">
          <Button ref={mainRef} type="button" variant={isOn ? "outline" : "default"} className="h-11 md:h-9" onClick={() => void sound()}>
            {isOn ? "Testar o som" : "Ativar avisos com som"}
          </Button>
          {(isOn || onlyUntilChosen) && (
            <Button type="button" variant="ghost" className="h-11 md:h-9" onClick={turnOff}>
              {isOn ? "Desligar avisos" : "Agora não"}
            </Button>
          )}
        </div>
        <p role="status" className="text-sm empty:sr-only">
          {result}
        </p>
      </Card>
    </section>
  );
}
