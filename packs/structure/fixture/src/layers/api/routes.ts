import { save } from "../db/store";

export function route(): string {
  return "orders";
}

export function handle(): string {
  return save();
}
