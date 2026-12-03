import { z } from 'zod';
import { CiceroneError } from '../../errors/CiceroneError.js';
import { runAcli } from '../../runners/runAcli.js';
import { ErrorCode } from '../../schema/Event.js';

const WorkItem = z.object({ key: z.string(), fields: z.record(z.string(), z.unknown()) });
export type WorkItem = z.infer<typeof WorkItem>;

export class WorkItemNotViewed extends CiceroneError {
  constructor(
    key: string,
    readonly stderr: string
  ) {
    super(ErrorCode.EXTERNAL, `acli could not view ${key}`);
  }
}

export async function viewWorkItem(key: string): Promise<WorkItem> {
  const { exitCode, stdout, stderr } = await runAcli([
    'jira',
    'workitem',
    'view',
    key,
    '--json',
    '--fields',
    '*all'
  ]);
  if (exitCode !== 0) {
    throw new WorkItemNotViewed(key, stderr);
  }
  const parsed = WorkItem.safeParse(parseJson(stdout));
  if (!parsed.success) {
    throw new CiceroneError(ErrorCode.EXTERNAL, `acli printed no work item for ${key}`);
  }
  return parsed.data;
}

function parseJson(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    return null;
  }
}
