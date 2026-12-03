import { CiceroneError } from '../../errors/CiceroneError.js';
import type { AcliRunner } from '../../runners/runAcli.js';

const SIGNED_IN = '✓ Authenticated';
const SITE = 'Site:';

type JiraSite = { timedOut: boolean; signedIn: boolean; site: string | null };

export async function jiraSite(run: AcliRunner): Promise<JiraSite> {
  const said = await run(['jira', 'auth', 'status']).catch((error: unknown) => {
    if (error instanceof CiceroneError) {
      return null;
    }
    throw error;
  });
  const lines = said?.stdout.split('\n').map((line) => line.trim()) ?? [];
  if (said?.exitCode !== 0 || !lines.includes(SIGNED_IN)) {
    return { timedOut: said?.timedOut ?? false, signedIn: false, site: null };
  }
  const site = lines
    .find((line) => line.startsWith(SITE))
    ?.slice(SITE.length)
    .trim();
  return { timedOut: false, signedIn: true, site: site || null };
}
