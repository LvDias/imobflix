const texts = {
  429: ["Muitos acessos em pouco tempo.", "Espere um minuto e atualize a página."],
  503: ["O site está fora do ar por alguns minutos.", "Tente de novo daqui a pouco."],
} as const;

export function pausePage(status: keyof typeof texts) {
  const [title, advice] = texts[status];
  return `<!doctype html>
<html lang="pt-BR">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${title}</title>
<style>
:root { color-scheme: light; }
body { margin: 0; background: #fff; color: #171717; font-family: system-ui, sans-serif; line-height: 1.5; }
main { box-sizing: border-box; max-width: 40rem; margin: 0 auto; padding: 4rem 1rem; }
h1 { margin: 0 0 0.5rem; font-size: 1.5rem; line-height: 1.25; }
p { margin: 0; }
</style>
</head>
<body><main><h1>${title}</h1><p>${advice}</p></main></body>
</html>
`;
}
