import { z } from 'zod';

export enum Tool {
  GIT = 'git',
  GH = 'gh',
  ACLI = 'acli',
  CLAUDE = 'claude',
  CODEX = 'codex'
}

export const ToolCheck = z.strictObject({
  tool: z.enum(Tool),
  isInstalled: z.boolean(),
  version: z.string().nullable(),
  isSignedIn: z.boolean().nullable(),
  hint: z.string().nullable()
});
export type ToolCheck = z.infer<typeof ToolCheck>;

export const DoctorReport = z.strictObject({ isReady: z.boolean(), tools: z.array(ToolCheck) });
export type DoctorReport = z.infer<typeof DoctorReport>;
