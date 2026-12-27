import { cn } from "cn";
import { accents } from "../components/site-frame";
import type { Site } from "../types";
import type { Template } from "./api";

type Look = Template["look"];

const Line = ({ className }: { className?: string }) => <span className={cn("block h-1 bg-foreground/25", className)} />;
const Picture = ({ className }: { className?: string }) => <span className={cn("block bg-foreground/20", className)} />;
const Action = ({ className }: { className?: string }) => <span className={cn("block h-2 w-2/5 bg-(--site-accent)", className)} />;

const Face = ({ className }: { className?: string }) => (
  <span className={cn("grid grid-rows-[2fr_1fr] justify-items-center overflow-hidden bg-foreground/15", className)}>
    <span className="mt-[15%] aspect-square h-3/5 self-start rounded-full bg-foreground/45" />
    <span className="h-full w-3/5 self-end rounded-t-full bg-foreground/45" />
  </span>
);

function Opening({ size, picture }: Look["opening"]) {
  const words = (
    <span className="grid min-w-0 flex-1 gap-1.5">
      <Line className={cn("bg-foreground/80", size === "large" ? "h-3 w-4/5" : "h-2 w-full")} />
      <Line className="w-3/5" />
      <Action className={size === "large" ? undefined : "w-3/5"} />
    </span>
  );
  const isFace = picture?.source === "portrait";
  if (size === "small") {
    return (
      <span className="flex items-center gap-2">
        {picture && (isFace ? <Face className="size-8 shrink-0" /> : <Picture className="size-8 shrink-0" />)}
        {words}
      </span>
    );
  }
  return (
    <span className="grid gap-2">
      {words}
      {picture && (isFace ? <Face className="aspect-5/4 w-full" /> : <Picture className="aspect-5/4 w-full" />)}
    </span>
  );
}

const Card = ({ isWide = false }: { isWide?: boolean }) => (
  <span className="grid min-w-0 gap-1">
    <Picture className={isWide ? "aspect-video" : "aspect-4/3"} />
    <Line className="w-4/5 bg-foreground/60" />
  </span>
);

const Row = () => (
  <span className="flex items-center gap-1.5">
    <Picture className="h-5 w-7 shrink-0" />
    <Line className="flex-1 bg-foreground/60" />
  </span>
);

function Block(block: Look["home"][number]) {
  switch (block.block) {
    case "search":
      return (
        <span className="grid gap-1.5 bg-foreground/8 p-1.5">
          <span className="block h-2 border border-foreground/40 bg-background" />
          <Action className="w-full" />
        </span>
      );
    case "highlights":
      if (block.size === "list") {
        return (
          <span className="grid gap-1.5">
            <Row />
            <Row />
            <Row />
          </span>
        );
      }
      return (
        <span className="grid grid-cols-2 gap-1.5">
          {block.size === "first_large" && (
            <span className="col-span-2">
              <Card isWide />
            </span>
          )}
          <Card />
          <Card />
        </span>
      );
    case "about":
      return (
        <span className="grid gap-1">
          <Line className="h-1.5 w-1/2 bg-foreground/60" />
          <Line />
          <Line />
          <Line className="w-3/4" />
        </span>
      );
    case "areas":
      return (
        <span className="flex flex-wrap gap-1.5">
          {["w-2/5", "w-1/3", "w-1/4", "w-1/2"].map((width) => (
            <Line key={width} className={cn("h-2 bg-foreground/60", width)} />
          ))}
        </span>
      );
    case "contact":
      return (
        <span className="flex items-center gap-1.5 bg-foreground/8 p-1.5">
          <Line className="flex-1 bg-foreground/60" />
          <Action className="w-1/3" />
        </span>
      );
  }
}

// The home on a phone, drawn from the arrangement itself: it can never show what the template does not have. The pages of the
// panel do not have `site.css`, so the light background is here: without it, in the dark theme, dark ink lies on a dark page.
export function TemplateDrawing({ look, accent, className }: { look: Look; accent: Site["accent"]; className?: string }) {
  return (
    <span
      aria-hidden
      style={{ "--site-accent": accents[accent] } as React.CSSProperties}
      className={cn("site flex aspect-9/16 bg-background min-h-0! w-full flex-col gap-3 overflow-hidden border p-2.5", className)}
    >
      <span className="flex items-center gap-1">
        <span className="size-2 rounded-full bg-foreground/45" />
        <Line className="w-1/3" />
      </span>
      <Opening {...look.opening} />
      {look.home.map((block) => (
        <Block key={block.block} {...block} />
      ))}
    </span>
  );
}

// Of a size of the highlights, for who chooses it.
export function HighlightsDrawing({ size }: { size: "first_large" | "equal" | "list" }) {
  return (
    <span aria-hidden className="site block min-h-0! w-full border bg-background p-1.5">
      <Block block="highlights" size={size} up_to={3} />
    </span>
  );
}

// Light also in the dark theme, as the site is.
export function AccentDrawing({ accent }: { accent: Site["accent"] }) {
  return <span aria-hidden className="site block size-6 min-h-0! rounded-full border" style={{ background: accents[accent] }} />;
}
