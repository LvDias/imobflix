import { Fragment } from "react";

type Block =
  | { type: "text"; lines: string[] }
  | { type: "list"; start?: number; items: string[] }
  | { type: "table"; rows: string[][] };

const separator = /^\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/;
const cellsOf = (line: string) =>
  line
    .trim()
    .replace(/^\||\|$/g, "")
    .split("|")
    .map((cell) => cell.trim());

// Only the marks of docs/conventions/assistant.md. Anything else, HTML and addresses too, stays as plain text.
function blocksOf(text: string) {
  const blocks: Block[] = [];
  let last: Block | undefined;
  const add = (block: Block) => {
    blocks.push(block);
    last = block;
  };
  for (const line of text.split("\n")) {
    const item = /^\s*(?:-|(\d{1,9})\.)\s+(.*)$/.exec(line);
    const title = /^\s*#+\s+(.*)$/.exec(line);
    if (!line.trim()) last = undefined;
    else if (line.trimStart().startsWith("|")) {
      if (last?.type !== "table") add({ type: "table", rows: [cellsOf(line)] });
      else if (!separator.test(line)) last.rows.push(cellsOf(line));
    } else if (item) {
      const start = item[1] ? Number(item[1]) : undefined;
      if (last?.type === "list" && (last.start === undefined) === (start === undefined)) last.items.push(item[2]);
      else add({ type: "list", start, items: [item[2]] });
    } else if (title) {
      add({ type: "text", lines: [`**${title[1].replaceAll("**", "")}**`] });
      last = undefined;
    } else if (last?.type === "text") last.lines.push(line);
    else add({ type: "text", lines: [line] });
  }
  return blocks;
}

function Bold({ children }: { children: string }) {
  return children
    .split(/\*\*(.+?)\*\*/g)
    .map((part, index) => (index % 2 ? <strong key={index}>{part}</strong> : <Fragment key={index}>{part}</Fragment>));
}

export function AnswerText({ children }: { children: string }) {
  return (
    <div className="space-y-3 wrap-anywhere">
      {blocksOf(children).map((block, index) => {
        if (block.type === "text") {
          return (
            <p key={index} className="whitespace-pre-wrap">
              <Bold>{block.lines.join("\n")}</Bold>
            </p>
          );
        }
        if (block.type === "list") {
          const List = block.start === undefined ? "ul" : "ol";
          return (
            <List
              key={index}
              start={block.start}
              className={`space-y-1 pl-5 ${block.start === undefined ? "list-disc" : "list-decimal"}`}
            >
              {block.items.map((item, position) => (
                <li key={position}>
                  <Bold>{item}</Bold>
                </li>
              ))}
            </List>
          );
        }
        const [head, ...rows] = block.rows;
        return (
          <div
            key={index}
            role="region"
            aria-label={`Tabela: ${head.join(", ").replaceAll("**", "")}`}
            tabIndex={0}
            className="overflow-x-auto rounded-md border focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
          >
            <table className="w-full text-left wrap-normal">
              <thead className="border-b bg-muted">
                <tr>
                  {head.map((cell, position) => (
                    <th key={position} scope="col" className="px-3 py-2 font-semibold">
                      <Bold>{cell}</Bold>
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody className="divide-y">
                {rows.map((row, position) => (
                  <tr key={position}>
                    {row.map((cell, column) => (
                      <td key={column} className="px-3 py-2">
                        <Bold>{cell}</Bold>
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        );
      })}
    </div>
  );
}

export const plainText = (text: string) =>
  blocksOf(text)
    .flatMap((block) => {
      if (block.type === "text") return block.lines;
      return block.type === "list" ? block.items : block.rows.map((row) => row.join(", "));
    })
    .join("\n")
    .replaceAll("**", "");
