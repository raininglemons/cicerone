import { CiceroneError } from '../../errors/CiceroneError.js';
import { runAcli } from '../../runners/runAcli.js';

const SIGNED_IN = '✓ Authenticated';
const SITE = 'Site:';

export async function jiraSite(): Promise<{ signedIn: boolean; site: string | null }> {
  const said = await runAcli(['jira', 'auth', 'status']).catch((error: unknown) => {
    if (error instanceof CiceroneError) {
      return null;
    }
    throw error;
  });
  const lines = said?.stdout.split('\n').map((line) => line.trim()) ?? [];
  if (said?.exitCode !== 0 || !lines.includes(SIGNED_IN)) {
    return { signedIn: false, site: null };
  }
  const site = lines
    .find((line) => line.startsWith(SITE))
    ?.slice(SITE.length)
    .trim();
  return { signedIn: true, site: site || null };
}
