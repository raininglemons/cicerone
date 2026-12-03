import { CiceroneError } from '../../errors/CiceroneError.js';
import { runAcli } from '../../runners/runAcli.js';
import type { AcliRunner } from '../../runners/runAcli.js';
import { ErrorCode } from '../../schema/Event.js';
import type { Ticket } from '../../schema/Ticket.js';
import { TicketSourceKind } from '../../schema/Ticket.js';
import { capTicket } from '../capTicket.js';
import type { TicketHints, TicketSource } from '../TicketSource.js';
import { jiraSite } from './jiraSite.js';
import { renderWorkItem } from './renderWorkItem.js';
import type { WorkItem } from './viewWorkItem.js';
import { acliTimedOut, viewWorkItem, WorkItemNotViewed } from './viewWorkItem.js';

const KEY = /^[A-Za-z][A-Za-z0-9]{1,9}-\d+$/;
const KEY_IN_TEXT = /(?<![A-Za-z0-9])[A-Za-z][A-Za-z0-9]{1,9}-\d+(?![A-Za-z0-9])/;

export function jiraTicketSource(run: AcliRunner = runAcli): TicketSource {
  return {
    kind: TicketSourceKind.JIRA,

    parseKey(flag: string): string | null {
      const value = flag.trim();
      return KEY.test(value) ? value.toUpperCase() : null;
    },

    detect(hints: TicketHints): string | null {
      const found = KEY_IN_TEXT.exec(hints.headRef) ?? KEY_IN_TEXT.exec(hints.title);
      return found ? found[0].toUpperCase() : null;
    },

    async fetch(key: string): Promise<Ticket> {
      let item: WorkItem;
      try {
        item = await viewWorkItem(key, run);
      } catch (error) {
        if (error instanceof WorkItemNotViewed) {
          throw await whyNotViewed(key, error.stderr, run);
        }
        throw error;
      }
      const { site } = await jiraSite(run);
      return capTicket({
        source: TicketSourceKind.JIRA,
        key: item.key,
        url: site === null ? null : `https://${site}/browse/${item.key}`,
        ...renderWorkItem(item.fields),
        criteria: [],
        omitted: null
      });
    }
  };
}

// acli prints the same error for a signed-out view and a missing key, so auth status tells them apart.
async function whyNotViewed(key: string, stderr: string, run: AcliRunner): Promise<CiceroneError> {
  const { timedOut, signedIn, site } = await jiraSite(run);
  if (timedOut) {
    return acliTimedOut(key);
  }
  if (!signedIn) {
    return new CiceroneError(
      ErrorCode.PREREQUISITE,
      'acli is not signed in to Jira; run acli jira auth login'
    );
  }
  const where = site ?? 'the Jira site acli is signed in to';
  const said = stderr
    .split('\n')
    .map((line) => line.trim())
    .find((line) => line !== '');
  return new CiceroneError(
    ErrorCode.EXTERNAL,
    said === undefined
      ? `${key} wasn't found on ${where}`
      : `${key} wasn't found on ${where}: ${said}`
  );
}
