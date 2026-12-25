export type State = { code: string; name: string; capital: string };

export const states: State[] = [
  ["AC", "Acre", "Rio Branco"],
  ["AL", "Alagoas", "Maceió"],
  ["AP", "Amapá", "Macapá"],
  ["AM", "Amazonas", "Manaus"],
  ["BA", "Bahia", "Salvador"],
  ["CE", "Ceará", "Fortaleza"],
  ["DF", "Distrito Federal", "Brasília"],
  ["ES", "Espírito Santo", "Vitória"],
  ["GO", "Goiás", "Goiânia"],
  ["MA", "Maranhão", "São Luís"],
  ["MT", "Mato Grosso", "Cuiabá"],
  ["MS", "Mato Grosso do Sul", "Campo Grande"],
  ["MG", "Minas Gerais", "Belo Horizonte"],
  ["PA", "Pará", "Belém"],
  ["PB", "Paraíba", "João Pessoa"],
  ["PR", "Paraná", "Curitiba"],
  ["PE", "Pernambuco", "Recife"],
  ["PI", "Piauí", "Teresina"],
  ["RJ", "Rio de Janeiro", "Rio de Janeiro"],
  ["RN", "Rio Grande do Norte", "Natal"],
  ["RS", "Rio Grande do Sul", "Porto Alegre"],
  ["RO", "Rondônia", "Porto Velho"],
  ["RR", "Roraima", "Boa Vista"],
  ["SC", "Santa Catarina", "Florianópolis"],
  ["SP", "São Paulo", "São Paulo"],
  ["SE", "Sergipe", "Aracaju"],
  ["TO", "Tocantins", "Palmas"],
].map(([code, name, capital]) => ({ code, name, capital }));

/** Only the letters, to compare a name without its accents, hyphens, apostrophes and spaces. */
export const lettersOf = (text: string) => text.normalize("NFD").toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");

/** As the API, and with its words. */
export const notAState = "Escolha um estado da lista.";
export const isState = (code: string) => states.some((state) => state.code === code);

/** By the code or the name, whole. */
export const stateOf = (typed: string) =>
  states.find(({ code, name }) => [code, name].some((one) => lettersOf(one) === lettersOf(typed)))?.code;

/** The ones that start so, by the code first, and then the ones with another word that does. */
export function findStates(typed: string) {
  const letters = lettersOf(typed);
  const starts = (text: string) => lettersOf(text).startsWith(letters);
  const byCode = states.filter(({ code }) => starts(code));
  const byName = states.filter(({ name }) => starts(name));
  const byWord = states.filter(({ name }) => name.split(" ").some(starts));
  return [...new Set([...byCode, ...byName, ...byWord])];
}
