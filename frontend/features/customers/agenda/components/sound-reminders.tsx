"use client";

import { Bell, BellOff } from "lucide-react";
import { useId, useRef, useState } from "react";
import { cn } from "cn";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { usePushDevice } from "../api/use-push-device";
import { PushReminders } from "./push-reminders";
import { choose, useReminderChoice } from "./reminder-choice";
import { playReminder } from "./reminder-sound";

const played = "O som tocou agora. Se você não ouviu, confira o volume do aparelho e se esta aba está sem som.";
const refused =
  "O navegador não deixou tocar o som. Os avisos aparecem na tela mesmo assim. Libere o som deste site nas configurações do navegador e teste de novo.";
const notKept = "Este navegador não guardou a sua escolha.";

export function SoundReminders() {
  const id = useId();
  const mainRef = useRef<HTMLButtonElement>(null);
  const isOn = useReminderChoice() === "on";
  const [result, setResult] = useState("");

  async function sound() {
    // Before anything else: the browser only accepts it as a part of the press.
    const playing = playReminder();
    const isKept = isOn || choose("on");
    setResult(isKept ? ((await playing) ? played : refused) : notKept);
  }

  function turnOff() {
    if (!choose("off")) return setResult(notKept);
    setResult("");
    mainRef.current?.focus();
  }

  return (
    <section aria-labelledby={id} className="space-y-3">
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
        {isOn && (
          <Button type="button" variant="ghost" className="h-11 md:h-9" onClick={turnOff}>
            Desligar avisos
          </Button>
        )}
      </div>
      <p role="status" className="text-sm empty:sr-only">
        {result}
      </p>
    </section>
  );
}

export function RemindersButton({ className }: { className?: string }) {
  // Only what `PushWatch` or the popup already read.
  const { data: device } = usePushDevice({ enabled: false });
  const hasSound = useReminderChoice() === "on";
  const isOn = hasSound || !!device?.isOn;
  const Icon = isOn ? Bell : BellOff;
  return (
    <Popover>
      <PopoverTrigger asChild>
        <Button
          variant="ghost"
          className={cn("size-11 p-0 md:size-9", className)}
          title="Avisos da agenda"
          aria-label={`Avisos da agenda: ${isOn ? "ligados" : "desligados"}`}
        >
          <Icon aria-hidden />
        </Button>
      </PopoverTrigger>
      <PopoverContent align="end" aria-label="Avisos da agenda">
        <SoundReminders />
        <PushReminders />
      </PopoverContent>
    </Popover>
  );
}
