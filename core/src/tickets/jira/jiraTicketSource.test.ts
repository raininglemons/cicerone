import { describe, expect, it } from 'vitest';
import type { AcliReply } from '../../runners/runAcli.js';
import { ErrorCode } from '../../schema/Event.js';
import { jiraTicketSource } from './jiraTicketSource.js';

const VIEW = 'jira workitem view HAY-318 --json --fields *all';
const AUTH_STATUS = 'jira auth status';
const TIMED_OUT: AcliReply = { exitCode: 1, stdout: '', stderr: '', timedOut: true };
const NOT_VIEWED: AcliReply = {
  exitCode: 1,
  stdout: '',
  stderr: '✗ Error: failed to fetch work item details',
  timedOut: false
};

function acli(replies: Record<string, AcliReply>) {
  const calls: string[] = [];
  const run = (args: string[]): Promise<AcliReply> => {
    const call = args.join(' ');
    calls.push(call);
    const reply = replies[call];
    return reply ? Promise.resolve(reply) : Promise.reject(new Error(`unexpected acli ${call}`));
  };
  return { calls, source: jiraTicketSource(run) };
}

describe('jiraTicketSource', () => {
  it('reports a view that timed out as such, without asking auth status', async () => {
    const { calls, source } = acli({ [VIEW]: TIMED_OUT });

    await expect(source.fetch('HAY-318')).rejects.toMatchObject({
      code: ErrorCode.EXTERNAL,
      message: 'acli jira did not answer within 30 s for HAY-318'
    });
    expect(calls).toEqual([VIEW]);
  });

  it('reports an auth status that timed out as a timeout, not as signed out', async () => {
    const { calls, source } = acli({ [VIEW]: NOT_VIEWED, [AUTH_STATUS]: TIMED_OUT });

    await expect(source.fetch('HAY-318')).rejects.toMatchObject({
      code: ErrorCode.EXTERNAL,
      message: 'acli jira did not answer within 30 s for HAY-318'
    });
    expect(calls).toEqual([VIEW, AUTH_STATUS]);
  });
});
