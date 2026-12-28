"use client";

import { useId, useState } from "react";
import { failureText } from "@/components/shared/failure-text";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { acceptsPush, useChoosePush, usePushDevice, usePushKeptOn } from "../api/use-push-device";

const denied = "O navegador não permitiu os avisos. Libere as notificações deste site nas configurações do navegador e tente de novo.";
const failed = "Este navegador não conseguiu ligar os avisos. Verifique sua conexão e tente de novo.";

export function PushWatch() {
  usePushKeptOn(useCurrentUser().data?.workspace?.permissions.includes("customer:read") ?? false);
  return null;
}

export function PushReminders() {
  const id = useId();
  const { data: device } = usePushDevice();
  const choice = useChoosePush();
  const [result, setResult] = useState("");
  if (!device) return null;
  const { publicKey, isOn } = device;

  async function press() {
    setResult("");
    try {
      // Before anything else: the browser only asks as a part of the press.
      if (!isOn && (await Notification.requestPermission()) !== "granted") return setResult(denied);
      await choice.mutateAsync(isOn ? null : publicKey);
      setResult(isOn ? "Avisos desligados neste aparelho." : "Avisos ligados neste aparelho.");
    } catch (error) {
      setResult(error instanceof ApiError ? failureText(error) : failed);
    }
  }

  return (
    <section aria-labelledby={id} className="mt-4 space-y-3 border-t pt-4">
      <h2 id={id} className="text-base font-semibold">
        Com o Imobflix fechado
      </h2>
      <p className="text-sm text-muted-foreground">
        Este aparelho avisa 10 minutos antes de cada follow-up seu que tem horário, sem o nome do cliente. No iPhone e no iPad, só com o
        Imobflix aberto pela tela de início (iOS 16.4 ou mais novo).
      </p>
      {acceptsPush() ? (
        <Button
          type="button"
          variant="outline"
          className="h-11 md:h-9"
          aria-disabled={choice.isPending}
          onClick={() => !choice.isPending && void press()}
        >
          {isOn ? "Desligar neste aparelho" : "Ligar neste aparelho"}
        </Button>
      ) : (
        <p className="text-sm">
          Aberto assim, este navegador não recebe esses avisos. No iPhone ou iPad: no Safari, toque em Compartilhar e em Adicionar à Tela de
          Início, abra por lá, entre e ligue. Se você já tinha o ícone, remova e adicione de novo.
        </p>
      )}
      <p role="status" className="text-sm empty:sr-only">
        {result}
      </p>
    </section>
  );
}
