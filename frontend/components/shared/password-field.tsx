"use client";

import { useEffect, useId, useRef, useState } from "react";
import { Circle, CircleCheck, Eye, EyeOff } from "lucide-react";
import { cn } from "cn";
import { Input } from "@/components/ui/input";
import { passwordRules } from "./password-rules";

export function PasswordField({
  value,
  showRules = false,
  className,
  "aria-describedby": describedBy,
  ...props
}: Omit<React.ComponentProps<"input">, "type" | "value"> & { value: string; showRules?: boolean }) {
  const [visible, setVisible] = useState(false);
  const wrapperRef = useRef<HTMLDivElement>(null);
  const rulesId = useId();

  useEffect(() => {
    const form = wrapperRef.current?.closest("form");
    const hide = () => setVisible(false);
    form?.addEventListener("submit", hide);
    return () => form?.removeEventListener("submit", hide);
  }, []);

  const Icon = visible ? EyeOff : Eye;
  return (
    <div ref={wrapperRef} className="space-y-2">
      <div className="relative">
        <Input
          {...props}
          data-password
          type={visible ? "text" : "password"}
          value={value}
          autoCapitalize="none"
          autoCorrect="off"
          spellCheck={false}
          aria-describedby={[describedBy, showRules && rulesId].filter(Boolean).join(" ") || undefined}
          className={cn("pr-12 md:h-11", className)}
        />
        <button
          type="button"
          aria-label={visible ? "Ocultar senha" : "Mostrar senha"}
          onClick={() => setVisible(!visible)}
          className="absolute inset-y-0 right-0 flex w-11 items-center justify-center rounded-md text-muted-foreground hover:text-foreground"
        >
          <Icon className="size-5" aria-hidden />
        </button>
      </div>
      {showRules && (
        <>
          <ul id={rulesId} className="space-y-1 text-sm">
            {passwordRules.map((rule) => {
              const met = rule.isMet(value);
              const RuleIcon = met ? CircleCheck : Circle;
              return (
                <li key={rule.label} className="flex items-start gap-1.5">
                  <RuleIcon
                    className={cn("mt-0.5 size-4 shrink-0", met ? "text-success" : "text-muted-foreground")}
                    aria-hidden
                  />
                  <span>
                    {rule.label}{" "}
                    <span className="sr-only">{met ? "(cumprida)" : "(pendente)"}</span>
                  </span>
                </li>
              );
            })}
          </ul>
          <p role="status" className="sr-only">
            {passwordRules.every((rule) => rule.isMet(value)) && "A senha atende às regras."}
          </p>
        </>
      )}
    </div>
  );
}
