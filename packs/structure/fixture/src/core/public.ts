import { secret } from "./internal/secret";

export function reveal(): string {
  return secret();
}
