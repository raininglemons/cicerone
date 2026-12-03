import type { z } from 'zod';

// A CLI can print a proxy's HTML page or a cut-off body; null lets each caller say what that costs.
export function parseCliJson<S extends z.ZodType>(stdout: string, schema: S): z.output<S> | null {
  let json: unknown;
  try {
    json = JSON.parse(stdout);
  } catch {
    return null;
  }
  const parsed = schema.safeParse(json);
  return parsed.success ? parsed.data : null;
}
