import { z } from 'zod';

export enum ToolName {
  GIT = 'git',
  GH = 'gh',
  NODE = 'node',
  CLAUDE = 'claude',
  CODEX = 'codex',
  ACLI = 'acli',
  AZ = 'az',
  AZ_DEVOPS = 'az-devops'
}

export const ToolReport = z.strictObject({
  name: z.enum(ToolName),
  installed: z.boolean(),
  version: z.string().nullable(),
  signedIn: z.boolean().nullable(),
  account: z.string().nullable(),
  hint: z.string().nullable()
});
export type ToolReport = z.infer<typeof ToolReport>;

export const DoctorReport = z.strictObject({
  tools: z.array(ToolReport),
  ready: z.boolean()
});
export type DoctorReport = z.infer<typeof DoctorReport>;
