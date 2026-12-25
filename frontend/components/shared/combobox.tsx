"use client";

import { useEffect, useId, useState } from "react";
import { cn } from "cn";
import { Input } from "@/components/ui/input";

export type ComboboxOption = { key: string; name: string; about?: string };

/**
 * A text field that offers what may be meant: arrows and Enter, or a touch, choose. It never forces: leaving the field
 * keeps what was typed. `browse` also opens the list by a click or an arrow, before anything is typed.
 */
export function Combobox<Option extends ComboboxOption>({
  value,
  options,
  current,
  browse = false,
  onType,
  onPick,
  onClick,
  onBlur,
  ...props
}: Omit<React.ComponentProps<"input">, "value" | "onChange" | "onKeyDown"> & {
  value: string;
  options: Option[];
  /** The key of the one already chosen, where a list opened by hand starts. */
  current?: string;
  browse?: boolean;
  onType: (text: string, field: HTMLInputElement) => void;
  onPick: (option: Option) => void;
}) {
  const [isAsked, setAsked] = useState(false);
  const [chosen, setChosen] = useState(0);
  const [room, setRoom] = useState({ isAtRight: false, width: 0 });
  const listId = useId();
  const isOpen = isAsked && options.length > 0;
  // The options may change under it, when the list arrives.
  const place = Math.min(chosen, options.length - 1);

  useEffect(() => {
    if (!isOpen) return;
    // The sheet listens on the document and would close: the first Escape is of the list.
    const close = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      setAsked(false);
    };
    window.addEventListener("keydown", close, true);
    return () => window.removeEventListener("keydown", close, true);
  }, [isOpen]);

  /** A name longer than a narrow field goes over its neighbour, and never out of the screen. */
  function measure(field: HTMLInputElement) {
    const { left, right } = field.getBoundingClientRect();
    const screen = document.documentElement.clientWidth;
    const isAtRight = left + right > screen + 1;
    setRoom({ isAtRight, width: (isAtRight ? right : screen - left) - 16 });
  }

  function ask() {
    setChosen(Math.max(0, options.findIndex(({ key }) => key === current)));
    setAsked(true);
  }

  function pick(option: Option) {
    setAsked(false);
    onPick(option);
  }

  function onKeyDown(event: React.KeyboardEvent<HTMLInputElement>) {
    // While an accent or a word is being composed, the keys are of the keyboard.
    if (event.nativeEvent.isComposing) return;
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!isOpen) {
      if (!browse || !step || !options.length) return;
      measure(event.currentTarget);
      ask();
    } else if (step) setChosen((place + step + options.length) % options.length);
    else if (event.key === "Enter") pick(options[place]);
    else return;
    event.preventDefault();
  }

  return (
    <div className="relative">
      <Input
        autoComplete="off"
        autoCorrect="off"
        spellCheck={false}
        {...props}
        role="combobox"
        aria-expanded={isOpen}
        aria-controls={isOpen ? listId : undefined}
        aria-autocomplete="list"
        aria-activedescendant={isOpen ? `${listId}-${place}` : undefined}
        value={value}
        onChange={(event) => {
          measure(event.target);
          setChosen(0);
          setAsked(true);
          onType(event.target.value, event.target);
        }}
        onClick={(event) => {
          measure(event.currentTarget);
          if (browse && !isOpen) ask();
          onClick?.(event);
        }}
        onKeyDown={onKeyDown}
        onBlur={(event) => {
          setAsked(false);
          onBlur?.(event);
        }}
      />
      {isOpen && (
        <ul
          id={listId}
          role="listbox"
          aria-label="Sugestões"
          className={cn(
            "absolute z-10 mt-1 max-h-60 w-max min-w-full overflow-y-auto rounded-md border bg-popover p-1 text-popover-foreground shadow-md",
            room.isAtRight ? "right-0" : "left-0",
          )}
          style={{ maxWidth: `min(24rem, ${room.width}px)` }}
          // The field keeps the focus, and the cursor its place.
          onPointerDown={(event) => event.preventDefault()}
          onMouseDown={(event) => event.preventDefault()}
        >
          {options.map((option, index) => (
            <li
              key={option.key}
              id={`${listId}-${index}`}
              ref={index === place ? (item) => item?.scrollIntoView?.({ block: "nearest" }) : undefined}
              role="option"
              aria-selected={index === place}
              className={cn(
                "flex min-h-11 cursor-pointer flex-wrap items-center gap-x-3 rounded-sm px-2 py-1 text-sm md:min-h-9",
                index === place && "bg-accent text-accent-foreground",
              )}
              onClick={() => pick(option)}
            >
              {/* The space is for the name of the option, which is what it shows. */}
              <span className="min-w-0 font-medium wrap-anywhere">{option.name}</span>{" "}
              {option.about && <span className="text-xs">{option.about}</span>}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
