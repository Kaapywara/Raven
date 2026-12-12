import { enUS } from "./enUS";
import { ptBR, type AppStrings } from "./ptBR";

export type Locale = "pt-BR" | "en-US";

export function getStrings(locale: Locale): AppStrings {
  return locale === "en-US" ? enUS : ptBR;
}

export { ptBR, enUS };
export type { AppStrings };
