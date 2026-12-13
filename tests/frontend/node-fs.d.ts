// Minimal typing for the one Node builtin the stylesheet tests read with (no @types/node here).
declare module "node:fs" {
  export function readFileSync(path: string, encoding: "utf8"): string;
}
