import { fakeOrder } from "./__tests__/helpers";
import { secret } from "./core/internal/secret";

export function start(): string {
  return fakeOrder() + secret();
}
