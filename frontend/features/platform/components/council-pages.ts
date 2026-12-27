// Each address was opened by somebody of ours on 2026-12-26. It changes only here, by a pull request, and never has the number
// of anybody.
export const councilPages: Partial<Record<string, { search: string; certificate?: string }>> = {
  GO: {
    search: "https://www.crecigo.conselho.net.br/form_pesquisa_cadastro_geral_site.php",
    certificate: "https://www.crecigo.conselho.net.br/form_emite_certidao_regularidade.php",
  },
  SP: { search: "https://www.crecisp.gov.br/cidadao/buscaporcorretores" },
};
